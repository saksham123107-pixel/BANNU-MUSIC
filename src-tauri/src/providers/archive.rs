//! Internet Archive — openly licensed music.
//!
//! This adds a genuinely different kind of catalogue: public-domain and
//! Creative-Commons audio with **full-length playback**. It is the counterweight
//! to the preview-only sources (Deezer, iTunes), where the song is real but only
//! 30 seconds are licensed.
//!
//! How it works:
//!   1. `advancedsearch.php` finds items by free text, restricted to
//!      `mediatype:audio`, a declared `licenseurl`, and moderated music
//!      collections.
//!   2. Each item is an album/folder. Playback needs the item's file list, so the
//!      track id is `"<identifier>/<filename>"` and `resolve_stream` fetches
//!      `/metadata/<identifier>` and picks the best playable audio file.
//!
//! Three honesty rules are enforced here and are why most of the code exists:
//!   * **Only openly licensed material.** The Archive is a user-upload site, so a
//!     plain text search returns rips of commercial albums whose uploader had no
//!     rights to them. Every query therefore requires `licenseurl:*` *and*
//!     membership of a moderated music collection. This provider serves
//!     public-domain and Creative-Commons audio only, and nothing in the UI
//!     claims otherwise.
//!   * **Restricted items are dropped.** Items in the lending library carry
//!     `access-restricted-item: "true"` and their files are `private: true`; the
//!     URLs return 403. Linking them would give the UI a play button that cannot
//!     play.
//!   * **Only audio derivative files are used** (MP3), never the original
//!     FLAC/WAV (large, and the webview cannot stream every codec), and never the
//!     PNG/spectrogram/analysis noise that sits beside them.

use super::{http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Track};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const SEARCH: &str = "https://archive.org/advancedsearch.php";
const METADATA: &str = "https://archive.org/metadata";
/// Downloads are served from this host; the item path is added by the caller.
const DOWNLOAD: &str = "https://archive.org/download";

/// Formats the webview can actually stream, best first.
const AUDIO_FORMATS: [&str; 4] = ["VBR MP3", "MP3", "64Kbps MP3", "Ogg Vorbis"];
/// How many albums to inspect when a search result must yield *songs*.
/// Five items x four tracks fills a result list while keeping the fan-out to
/// five cheap metadata requests.
const ITEM_PROBE: usize = 5;

pub struct InternetArchive;

impl InternetArchive {
    /// One search request returning item docs (each doc is an album).
    ///
    /// The aggregator asks a provider for tracks, artists *and* albums in
    /// parallel, which here would be three identical Solr queries. Results are
    /// therefore memoised for the duration of a fan-out.
    async fn search_items(&self, query: &str, rows: usize) -> Result<Vec<Value>> {
        let cache_key = format!("{rows}|{query}");
        // Scoped so the MutexGuard cannot live across the `.await` below.
        let cached = search_cache()
            .lock()
            .ok()
            .and_then(|c| c.get(&cache_key).cloned());
        if let Some(hit) = cached {
            return Ok(hit);
        }
        let docs = self.search_items_uncached(query, rows).await?;
        if let Ok(mut cache) = search_cache().lock() {
            if cache.len() >= 48 {
                cache.clear();
            }
            cache.insert(cache_key, docs.clone());
        }
        Ok(docs)
    }

    async fn search_items_uncached(&self, query: &str, rows: usize) -> Result<Vec<Value>> {
        // Free text goes into `q`. Three restrictions are appended and all are
        // load-bearing:
        //   * `mediatype:audio` keeps non-audio items out.
        //   * `licenseurl:*` keeps *unauthorised uploads* out. The Archive is a
        //     user-upload site: a plain text search happily returns rips of
        //     commercial albums that nobody licensed.
        //   * the collection list keeps results inside moderated, music-only
        //     collections: netlabels (openly licensed label releases), etree
        //     (taper-permitted live recordings), audio_music (general music) and
        //     78rpm (public-domain shellac transfers). `opensource_audio` is
        //     deliberately excluded — it is the unmoderated general bucket.
        let full = format!(
            "({query}) AND mediatype:audio AND licenseurl:* AND collection:(audio_music OR netlabels OR etree OR 78rpm)"
        );
        let rows_s = rows.to_string();
        let resp = http_client()
            .get(SEARCH)
            .query(&[
                ("q", full.as_str()),
                ("fl[]", "identifier"),
                ("fl[]", "title"),
                ("fl[]", "creator"),
                ("fl[]", "year"),
                ("rows", rows_s.as_str()),
                ("page", "1"),
                ("sort[]", "downloads desc"),
                ("output", "json"),
            ])
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited {
                retry_after_ms: 5_000,
            });
        }
        if !resp.status().is_success() {
            return Err(ProviderError::Api(format!("HTTP {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))?;
        Ok(body
            .pointer("/response/docs")
            .and_then(|d| d.as_array())
            .cloned()
            .unwrap_or_default())
    }

    /// Full file list for one item. Cached briefly: pressing play on several
    /// tracks from the same album should cost one request.
    async fn item_files(identifier: &str) -> Result<Value> {
        let cached = meta_cache()
            .lock()
            .ok()
            .and_then(|c| c.get(identifier).cloned());
        if let Some(hit) = cached {
            return Ok(hit);
        }
        let url = format!("{METADATA}/{identifier}");
        let resp = http_client()
            .get(&url)
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(ProviderError::Api(format!("HTTP {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))?;
        if let Ok(mut cache) = meta_cache().lock() {
            // Bounded: 32 items is plenty for a listening session.
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(identifier.to_string(), body.clone());
        }
        Ok(body)
    }

    /// Expands one item into playable tracks using its file list. Every file
    /// already carries `title`/`artist`/`album`/`length`, so nothing is guessed
    /// and each track gets a direct URL (no resolve round-trip).
    fn tracks_from_item(
        identifier: &str,
        files: &Value,
        fallback_artist: &str,
        max: usize,
    ) -> Vec<Track> {
        let meta = files.get("metadata").cloned().unwrap_or(Value::Null);
        let item_title = meta
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(identifier)
            .to_string();
        let item_artist = meta
            .get("creator")
            .and_then(|v| v.as_str())
            .unwrap_or(fallback_artist)
            .to_string();
        let item_year = meta
            .get("year")
            .or_else(|| meta.get("date"))
            .and_then(|v| v.as_str())
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());

        let mut out = Vec::new();
        let Some(arr) = files.get("files").and_then(|v| v.as_array()) else {
            return out;
        };
        for f in arr {
            if out.len() >= max {
                break;
            }
            // Private files only exist behind the lending wall.
            if f.get("private").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let format = f.get("format").and_then(|v| v.as_str()).unwrap_or("");
            // One track per song: the same song usually exists as MP3 *and* Ogg,
            // and listing both would double every album.
            if format != "VBR MP3" && format != "MP3" && format != "64Kbps MP3" {
                continue;
            }
            // `continue`, not `?`: one unnamed file must not abandon the list.
            let Some(name) = f.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let title = f
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| strip_extension(name));
            let artist = f
                .get("artist")
                .or_else(|| f.get("creator"))
                .and_then(|v| v.as_str())
                .filter(|a| !a.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| item_artist.clone());

            let mut track = Track::new("archive", format!("{identifier}/{name}"), title);
            track.artist = artist;
            track.album = f
                .get("album")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| item_title.clone());
            track.album_id = Some(format!("archive:{identifier}"));
            track.artwork = Some(format!("https://archive.org/services/img/{identifier}"));
            track.genre = f.get("genre").and_then(|v| v.as_str()).map(str::to_string);
            track.duration_ms = f
                .get("length")
                .and_then(|v| v.as_str())
                .map(|l| parse_length_secs(l).saturating_mul(1000))
                .unwrap_or(0);
            track.year = item_year;
            track.audio = AudioKind::Full;
            track.stream_url = Some(format!("{DOWNLOAD}/{identifier}/{}", encode_path(name)));
            out.push(track);
        }
        out
    }
}

fn search_cache() -> &'static Mutex<HashMap<String, Vec<Value>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<Value>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn meta_cache() -> &'static Mutex<HashMap<String, Value>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Picks the best playable audio file from an item's file list.
/// Returns `(filename, format, title, length_seconds)`.
fn best_audio_file(files: &Value, want: Option<&str>) -> Option<(String, String, String, u64)> {
    let arr = files.get("files")?.as_array()?;
    let mut candidates: Vec<(String, String, String, u64)> = Vec::new();
    for f in arr {
        // Private files only exist behind the lending wall.
        if f.get("private").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        // `continue`, not `?`: one unnamed file must not abandon the list.
        let Some(name) = f.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let format = f.get("format").and_then(|v| v.as_str()).unwrap_or("");
        if !AUDIO_FORMATS.contains(&format) {
            continue;
        }
        let length = f
            .get("length")
            .and_then(|v| v.as_str())
            .map(parse_length_secs)
            .unwrap_or(0);
        let title = f
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| strip_extension(name));
        candidates.push((name.to_string(), format.to_string(), title, length));
    }
    if candidates.is_empty() {
        return None;
    }
    // Honour an explicit request first, then prefer the most streamable format.
    if let Some(wanted) = want {
        if let Some(hit) = candidates.iter().find(|(n, _, _, _)| n == wanted) {
            return Some(hit.clone());
        }
    }
    candidates.sort_by_key(|(_, format, _, _)| {
        AUDIO_FORMATS
            .iter()
            .position(|x| x == format)
            .unwrap_or(99)
    });
    candidates.into_iter().next()
}

fn parse_length_secs(raw: &str) -> u64 {
    // The API gives either "593.86" or "00:07".
    if let Some((m, s)) = raw.split_once(':') {
        let mins = m.parse::<f64>().unwrap_or(0.0);
        let secs = s.parse::<f64>().unwrap_or(0.0);
        return ((mins * 60.0) + secs) as u64;
    }
    raw.parse::<f64>().unwrap_or(0.0) as u64
}

fn strip_extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(base, _)| base.to_string())
        .unwrap_or_else(|| name.to_string())
}

/// Percent-encodes a filename for the download path. Spaces and non-ASCII bytes
/// must be escaped; the Archive serves these names verbatim.
fn encode_path(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 8);
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

impl MusicProvider for InternetArchive {
    fn id(&self) -> &'static str {
        "archive"
    }
    fn name(&self) -> &'static str {
        "Internet Archive"
    }
    fn capability(&self) -> Capability {
        Capability::FullPlayback
    }
    fn note(&self) -> &'static str {
        "Public-domain and Creative-Commons audio. Full-length playback where the uploader set an open licence."
    }

    /// Excluded from the generic fan-out: producing *track* results here costs a
    /// metadata request per item, and Home issues ~11 searches. Searched
    /// deliberately instead (its own Home/Explore shelf, plus the `search`
    /// command's explicit merge).
    fn in_search_fanout(&self) -> bool {
        false
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a str,
        limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            // An item is an album, so returning items alone would fill the list
            // with release titles instead of songs. Each hit is expanded into its
            // tracks, concurrently, so this still costs about one round-trip.
            let docs = self.search_items(query, ITEM_PROBE).await?;
            let mut tasks = Vec::new();
            for doc in docs {
                let Some(identifier) = doc.get("identifier").and_then(|v| v.as_str()) else {
                    continue;
                };
                let creator = doc
                    .get("creator")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let id = identifier.to_string();
                tasks.push(tokio::spawn(async move {
                    let files = InternetArchive::item_files(&id).await.ok()?;
                    Some(InternetArchive::tracks_from_item(&id, &files, &creator, 4))
                }));
            }
            let mut tracks: Vec<Track> = Vec::new();
            for task in tasks {
                if let Ok(Some(list)) = task.await {
                    tracks.extend(list);
                }
                if tracks.len() >= limit {
                    break;
                }
            }
            tracks.truncate(limit);
            // An empty result is a real answer, not a failure: the aggregator
            // should report "provider ok, nothing matched".
            Ok(tracks)
        })
    }

    fn search_artists<'a>(
        &'a self,
        query: &'a str,
        limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        Box::pin(async move {
            // Artists are derived from item creators; the Archive has no artist
            // entity, so this stays deliberately conservative.
            let docs = self.search_items(query, limit).await?;
            let mut out: Vec<Artist> = Vec::new();
            for doc in docs {
                let name = match doc.get("creator") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Array(a)) => a
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    _ => continue,
                };
                if name.is_empty() || out.iter().any(|a| a.name == name) {
                    continue;
                }
                out.push(Artist {
                    id: format!("archive:{}", name.to_lowercase().replace(' ', "-")),
                    provider: "archive".to_string(),
                    name,
                    image: None,
                    followers: None,
                    genres: Vec::new(),
                });
            }
            Ok(out)
        })
    }

    fn search_albums<'a>(
        &'a self,
        query: &'a str,
        limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async move {
            let docs = self.search_items(query, limit).await?;
            Ok(docs
                .iter()
                .filter_map(|doc| {
                    let identifier = doc.get("identifier")?.as_str()?;
                    Some(Album {
                        id: format!("archive:{identifier}"),
                        provider: "archive".to_string(),
                        title: doc.get("title").and_then(|v| v.as_str())?.to_string(),
                        artist: match doc.get("creator") {
                            Some(Value::String(s)) => s.clone(),
                            _ => String::new(),
                        },
                        artwork: Some(format!("https://archive.org/services/img/{identifier}")),
                        year: doc
                            .get("year")
                            .and_then(|v| v.as_str())
                            .and_then(|y| y.get(0..4))
                            .and_then(|y| y.parse::<i32>().ok()),
                        track_count: None,
                    })
                })
                .collect())
        })
    }

    fn trending(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async move {
            // The Archive publishes no music chart. The honest equivalent is
            // "most-downloaded items among the moderated music collections",
            // which the request asks for with `sort=downloads desc`.
            let docs = self.search_items("mediatype:audio", ITEM_PROBE).await?;
            let mut tasks = Vec::new();
            for doc in docs {
                let Some(identifier) = doc.get("identifier").and_then(|v| v.as_str()) else {
                    continue;
                };
                let creator = doc
                    .get("creator")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let id = identifier.to_string();
                tasks.push(tokio::spawn(async move {
                    let files = InternetArchive::item_files(&id).await.ok()?;
                    Some(InternetArchive::tracks_from_item(&id, &files, &creator, 2))
                }));
            }
            let mut tracks = Vec::new();
            for task in tasks {
                if let Ok(Some(list)) = task.await {
                    tracks.extend(list);
                }
                if tracks.len() >= limit {
                    break;
                }
            }
            tracks.truncate(limit);
            Ok(tracks)
        })
    }

    fn artist_tracks(
        &self,
        artist_id: &str,
        limit: usize,
    ) -> super::BoxFut<'_, Result<Vec<Track>>> {
        // Cloned before the future exists: BoxFut is tied to `&self`, not to the
        // argument, so borrowing `artist_id` inside would outlive its lifetime.
        let artist_id = artist_id.to_string();
        Box::pin(async move {
            let name = artist_id
                .strip_prefix("archive:")
                .unwrap_or(&artist_id)
                .replace('-', " ");
            // Quoted so a two-word name is not split into an OR query.
            let docs = self
                .search_items(&format!("creator:(\"{name}\")"), ITEM_PROBE)
                .await?;
            let mut tasks = Vec::new();
            for doc in docs {
                let Some(identifier) = doc.get("identifier").and_then(|v| v.as_str()) else {
                    continue;
                };
                let creator = doc
                    .get("creator")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let id = identifier.to_string();
                tasks.push(tokio::spawn(async move {
                    let files = InternetArchive::item_files(&id).await.ok()?;
                    Some(InternetArchive::tracks_from_item(&id, &files, &creator, 4))
                }));
            }
            let mut tracks = Vec::new();
            for task in tasks {
                if let Ok(Some(list)) = task.await {
                    tracks.extend(list);
                }
                if tracks.len() >= limit {
                    break;
                }
            }
            tracks.truncate(limit);
            Ok(tracks)
        })
    }

    fn album_tracks(&self, album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        let album_id = album_id.to_string();
        Box::pin(async move {
            let identifier = album_id.strip_prefix("archive:").unwrap_or(&album_id);
            let files = Self::item_files(identifier).await?;
            let meta = files.get("metadata").cloned().unwrap_or(Value::Null);
            let title = meta
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(identifier)
                .to_string();
            let album = Album {
                id: format!("archive:{identifier}"),
                provider: "archive".to_string(),
                title,
                artist: meta
                    .get("creator")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                artwork: Some(format!("https://archive.org/services/img/{identifier}")),
                year: meta
                    .get("date")
                    .and_then(|v| v.as_str())
                    .and_then(|d| d.get(0..4))
                    .and_then(|y| y.parse::<i32>().ok()),
                track_count: None,
            };
            // Natural order is the uploader's track order; sorting by title would
            // scramble an album into alphabetical nonsense.
            let tracks = Self::tracks_from_item(identifier, &files, &album.artist, 200);
            Ok((album, tracks))
        })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        // Everything needed is cloned *before* the future is created: the trait
        // ties the future to `&self` only, so borrowing `track` inside it is a
        // lifetime error (`'1` data returned where `'2` was expected).
        let direct = track.stream_url.clone();
        let provider_id = track.provider_id.clone();
        Box::pin(async move {
            // Direct URL already known (album and search paths both set it).
            if let Some(url) = direct {
                return Ok(StreamTarget {
                    url,
                    kind: AudioKind::Full,
                    headers: Vec::new(),
                });
            }
            let (identifier, wanted) = match provider_id.split_once('/') {
                Some((id, file)) => (id.to_string(), Some(file.to_string())),
                None => (provider_id, None),
            };
            let files = Self::item_files(&identifier).await?;
            let (name, _, _, _) = best_audio_file(&files, wanted.as_deref()).ok_or_else(|| {
                ProviderError::Unsupported("this item has no openly playable audio file".into())
            })?;
            Ok(StreamTarget {
                url: format!("{DOWNLOAD}/{identifier}/{}", encode_path(&name)),
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let resp = http_client()
                .get(SEARCH)
                .query(&[
                    ("q", "mediatype:audio"),
                    ("rows", "1"),
                    ("output", "json"),
                ])
                .send()
                .await
                .map_err(|e| ProviderError::Network(e.to_string()))?;
            if resp.status().is_success() {
                Ok(())
            } else {
                Err(ProviderError::Api(format!("HTTP {}", resp.status())))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_mp3_over_flac() {
        let files = json!({ "files": [
            { "name": "x.flac", "format": "Flac", "length": "100.0" },
            { "name": "x.mp3", "format": "VBR MP3", "length": "100.0" },
        ]});
        let (name, format, _, len) = best_audio_file(&files, None).unwrap();
        assert_eq!(name, "x.mp3");
        assert_eq!(format, "VBR MP3");
        assert_eq!(len, 100);
    }

    #[test]
    fn skips_private_files() {
        // A lending-library item whose only files are private must yield nothing.
        let files = json!({ "files": [
            { "name": "secret.mp3", "format": "VBR MP3", "private": true },
        ]});
        assert!(best_audio_file(&files, None).is_none());
    }

    #[test]
    fn unnamed_file_does_not_abandon_the_list() {
        let files = json!({ "files": [
            { "format": "VBR MP3" },
            { "name": "ok.mp3", "format": "VBR MP3" },
        ]});
        assert_eq!(best_audio_file(&files, None).unwrap().0, "ok.mp3");
    }

    #[test]
    fn honours_explicit_request() {
        let files = json!({ "files": [
            { "name": "a.mp3", "format": "VBR MP3" },
            { "name": "b.ogg", "format": "Ogg Vorbis" },
        ]});
        assert_eq!(best_audio_file(&files, Some("b.ogg")).unwrap().0, "b.ogg");
    }

    #[test]
    fn parses_both_length_formats() {
        assert_eq!(parse_length_secs("593.86"), 593);
        assert_eq!(parse_length_secs("00:07"), 7);
        assert_eq!(parse_length_secs("01:30"), 90);
    }

    #[test]
    fn encodes_spaces_and_unicode() {
        assert_eq!(encode_path("a b.mp3"), "a%20b.mp3");
        assert_eq!(encode_path("é.mp3"), "%C3%A9.mp3");
    }

    #[test]
    fn expands_item_into_only_mp3_tracks() {
        // A real file list: one song exists as a FLAC original *and* a VBR MP3
        // derivative, plus cover art and analysis files. Exactly one track must
        // come out, pointing at the browser-streamable file.
        let files = json!({
            "metadata": { "title": "An Album", "creator": "An Artist", "year": "2021" },
            "files": [
                { "name": "01 song.flac", "format": "Flac", "length": "120.0" },
                { "name": "01 song.mp3", "format": "VBR MP3", "length": "120.0",
                  "title": "01 - Song", "track": "1" },
                { "name": "cover.jpg", "format": "JPEG" },
                { "name": "01 song_spectrogram.png", "format": "Spectrogram" },
            ]
        });
        let tracks = InternetArchive::tracks_from_item("item", &files, "An Artist", 50);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "01 - Song");
        assert_eq!(tracks[0].duration_ms, 120_000);
        assert_eq!(tracks[0].audio, AudioKind::Full);
        assert_eq!(tracks[0].album, "An Album");
        assert_eq!(tracks[0].year, Some(2021));
        assert_eq!(
            tracks[0].stream_url.as_deref(),
            Some("https://archive.org/download/item/01%20song.mp3")
        );
    }

    #[test]
    fn restricted_items_expand_to_nothing() {
        // Lending-library items: every playable file is private.
        let files = json!({
            "metadata": { "title": "Borrowed" },
            "files": [
                { "name": "01.mp3", "format": "VBR MP3", "private": true },
                { "name": "02.mp3", "format": "VBR MP3", "private": true },
            ]
        });
        assert!(InternetArchive::tracks_from_item("x", &files, "", 50).is_empty());
    }

    #[test]
    fn falls_back_to_item_creator_for_artist() {
        let files = json!({
            "metadata": { "title": "T", "creator": "Album Artist" },
            "files": [{ "name": "a.mp3", "format": "VBR MP3" }]
        });
        let tracks = InternetArchive::tracks_from_item("x", &files, "", 50);
        assert_eq!(tracks[0].artist, "Album Artist");
    }

    #[test]
    fn respects_track_cap() {
        let files = json!({
            "metadata": { "title": "T" },
            "files": [
                { "name": "a.mp3", "format": "VBR MP3" },
                { "name": "b.mp3", "format": "VBR MP3" },
                { "name": "c.mp3", "format": "VBR MP3" },
            ]
        });
        assert_eq!(InternetArchive::tracks_from_item("x", &files, "", 2).len(), 2);
    }
}

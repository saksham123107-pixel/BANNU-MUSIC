//! Openverse — a search index over openly licensed audio (Jamendo, Freesound,
//! Wikimedia Commons and others), run by WordPress/Automattic.
//!
//! Why this is worth a provider:
//!   * **Full-length tracks.** Jamendo records are complete songs, not 30-second
//!     previews. This is the honest answer to "why does playback stop at 0:30?"
//!     for independent and Indian-fusion music.
//!   * **No API key** for anonymous, rate-limited use (100 req/min burst,
//!     1000/day), which is plenty behind the aggregator's cache.
//!   * Every result carries an `attribution` string and a `license_url`, so the
//!     UI can credit the artist properly instead of stripping the licence.
//!
//! What it is *not*: a replacement for commercial catalogues. It indexes
//! CC-licensed work, so a search for a mainstream Bollywood hit returns covers
//! and similar material, not the original master. Results are labelled
//! accordingly rather than passed off as the commercial recording.

use super::{http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Track};
use serde_json::Value;

const BASE: &str = "https://api.openverse.org/v1/audio";

pub struct Openverse;

impl Openverse {
    async fn search_json(&self, query: &str, page_size: usize) -> Result<Vec<Value>> {
        let resp = http_client()
            .get(BASE)
            .query(&[
                ("q", query),
                ("page_size", &page_size.to_string()),
                ("license_type", "all-cc"),
                // Music only: the index also holds spoken word and field
                // recordings, which would be noise in a music search.
                ("category", "music"),
            ])
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited { retry_after_ms: 60_000 });
        }
        if !resp.status().is_success() {
            return Err(ProviderError::Api(format!("HTTP {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))?;
        Ok(body
            .get("results")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default())
    }

    fn to_track(doc: &Value) -> Option<Track> {
        // Without a `url` there is nothing to play; those rows are skipped
        // rather than shown with a dead play button.
        let url = doc.get("url").and_then(|v| v.as_str())?.to_string();
        if url.is_empty() {
            return None;
        }
        let id = doc.get("id").and_then(|v| v.as_str())?.to_string();
        let title = doc
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("Untitled");

        let mut track = Track::new("openverse", id, title);
        track.artist = doc
            .get("creator")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown artist")
            .to_string();
        track.album = doc
            .pointer("/audio_set/title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        // `duration` is milliseconds; 0 when the index does not know it.
        track.duration_ms = doc.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
        track.genre = doc
            .get("genres")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .map(str::to_string);
        track.artwork = doc
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        track.audio = AudioKind::Full;
        track.stream_url = Some(url);
        Some(track)
    }

    /// Human-readable licence, e.g. "CC BY-NC-SA 3.0" — shown in the UI so the
    /// attribution requirement is actually met.
    pub fn licence(doc: &Value) -> Option<String> {
        let code = doc.get("license").and_then(|v| v.as_str())?;
        let version = doc.get("license_version").and_then(|v| v.as_str());
        Some(match version {
            Some(v) => format!("CC {} {v}", code.to_uppercase()),
            None => format!("CC {}", code.to_uppercase()),
        })
    }
}

impl MusicProvider for Openverse {
    fn id(&self) -> &'static str {
        "openverse"
    }
    fn name(&self) -> &'static str {
        "Openverse"
    }
    fn capability(&self) -> Capability {
        Capability::FullPlayback
    }
    fn note(&self) -> &'static str {
        "Openly licensed music from Jamendo, Wikimedia and others. Full tracks, no key required; credit belongs to the uploader."
    }

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            let docs = self.search_json(query, limit.min(20)).await?;
            Ok(docs.iter().filter_map(Self::to_track).collect())
        })
    }

    fn search_artists<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        Box::pin(async move {
            let docs = self.search_json(query, limit.min(20)).await?;
            let mut out: Vec<Artist> = Vec::new();
            for doc in &docs {
                let Some(name) = doc.get("creator").and_then(|v| v.as_str()) else {
                    continue;
                };
                if name.is_empty() || out.iter().any(|a| a.name == name) {
                    continue;
                }
                out.push(Artist {
                    id: format!("openverse:{}", crate::models::normalise(name).replace(' ', "-")),
                    provider: "openverse".into(),
                    name: name.to_string(),
                    image: None,
                    followers: None,
                    genres: Vec::new(),
                });
            }
            Ok(out)
        })
    }

    fn search_albums<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async move {
            let docs = self.search_json(query, limit.min(20)).await?;
            let mut out: Vec<Album> = Vec::new();
            for doc in &docs {
                let Some(title) = doc.pointer("/audio_set/title").and_then(|v| v.as_str()) else {
                    continue;
                };
                if out.iter().any(|a| a.title == title) {
                    continue;
                }
                out.push(Album {
                    id: format!("openverse:{}", crate::models::normalise(title).replace(' ', "-")),
                    provider: "openverse".into(),
                    title: title.to_string(),
                    artist: doc
                        .get("creator")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    year: None,
                    artwork: None,
                    track_count: None,
                });
            }
            Ok(out)
        })
    }

    fn trending(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async move {
            // No popularity signal is exposed, so "trending" is an honest
            // broad-genre browse rather than an invented chart.
            let docs = self.search_json("electronic", limit.min(20)).await?;
            Ok(docs.iter().filter_map(Self::to_track).collect())
        })
    }

    fn artist_tracks(&self, artist_id: &str, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        // Cloned before the future exists: BoxFut is tied to `&self`, not to the
        // argument, so borrowing `artist_id` inside would outlive its lifetime.
        let artist_id = artist_id.to_string();
        Box::pin(async move {
            let name = artist_id
                .strip_prefix("openverse:")
                .unwrap_or(&artist_id)
                .replace('-', " ");
            let docs = self.search_json(&name, limit.min(20)).await?;
            let wanted = crate::models::normalise(&name);
            Ok(docs
                .iter()
                .filter(|d| {
                    d.get("creator")
                        .and_then(|v| v.as_str())
                        .map(|c| crate::models::normalise(c) == wanted)
                        .unwrap_or(false)
                })
                .filter_map(Self::to_track)
                .collect())
        })
    }

    fn album_tracks(&self, album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        let album_id = album_id.to_string();
        Box::pin(async move {
            let name = album_id
                .strip_prefix("openverse:")
                .unwrap_or(&album_id)
                .replace('-', " ");
            let docs = self.search_json(&name, 20).await?;
            let wanted = crate::models::normalise(&name);
            let tracks: Vec<Track> = docs
                .iter()
                .filter(|d| {
                    d.pointer("/audio_set/title")
                        .and_then(|v| v.as_str())
                        .map(|t| crate::models::normalise(t) == wanted)
                        .unwrap_or(false)
                })
                .filter_map(Self::to_track)
                .collect();
            if tracks.is_empty() {
                return Err(ProviderError::Api("album not found".into()));
            }
            let album = Album {
                id: album_id.clone(),
                provider: "openverse".into(),
                title: tracks[0].album.clone(),
                artist: tracks[0].artist.clone(),
                year: None,
                artwork: tracks[0].artwork.clone(),
                track_count: Some(tracks.len() as u32),
            };
            Ok((album, tracks))
        })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        // Cloned before the future exists: the trait ties it to `&self`, not to
        // `track`, so borrowing the argument inside is a lifetime error.
        let direct = track.stream_url.clone();
        Box::pin(async move {
            let url = direct
                .ok_or_else(|| ProviderError::Unsupported("no stream url on this record".into()))?;
            Ok(StreamTarget {
                url,
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }

    /// Excluded from the generic fan-out for the same reason as the Internet
    /// Archive: Home fires ~11 searches, and this provider is deliberately
    /// queried by the dedicated discovery shelves and the search command's
    /// time-boxed merge instead.
    fn in_search_fanout(&self) -> bool {
        false
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let resp = http_client()
                .get(BASE)
                .query(&[("q", "music"), ("page_size", "1")])
                .header("Accept", "application/json")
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
    fn maps_a_real_openverse_row() {
        let doc = json!({
            "id": "f1faa97c-c89f-4f58-93e9-cacda40c01dc",
            "title": "Bollywood Hills - Female Mix",
            "url": "https://prod-1.storage.jamendo.com/?trackid=1087507&format=mp32",
            "creator": "Hasenchat",
            "license": "by-nc-sa",
            "license_version": "3.0",
            "duration": 317000,
            "genres": ["indian"],
            "thumbnail": "https://api.openverse.org/v1/audio/x/thumb/",
            "audio_set": { "title": "Bollywood Hills - The Album" }
        });
        let t = Openverse::to_track(&doc).unwrap();
        assert_eq!(t.provider, "openverse");
        assert_eq!(t.title, "Bollywood Hills - Female Mix");
        assert_eq!(t.artist, "Hasenchat");
        assert_eq!(t.duration_ms, 317_000);
        assert_eq!(t.audio, AudioKind::Full, "full track, not a preview");
        assert!(t.stream_url.unwrap().contains("jamendo"));
        assert_eq!(Openverse::licence(&doc).as_deref(), Some("CC BY-NC-SA 3.0"));
    }

    #[test]
    fn rows_without_a_url_are_dropped() {
        // A play button that cannot play is worse than no row.
        let doc = json!({ "id": "x", "title": "No audio", "creator": "A" });
        assert!(Openverse::to_track(&doc).is_none());
    }

    #[test]
    fn missing_creator_and_title_stay_honest() {
        let doc = json!({ "id": "x", "url": "https://example.test/a.mp3", "title": "  " });
        let t = Openverse::to_track(&doc).unwrap();
        assert_eq!(t.title, "Untitled");
        assert_eq!(t.artist, "Unknown artist");
    }

    #[test]
    fn licence_without_version() {
        let doc = json!({ "license": "by" });
        assert_eq!(Openverse::licence(&doc).as_deref(), Some("CC BY"));
    }
}

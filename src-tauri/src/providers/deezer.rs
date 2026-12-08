//! Deezer — the largest openly queryable catalogue (90M+ tracks) for search,
//! artwork and charts. It needs no API key, but it only exposes **30-second
//! official previews** and sends no CORS headers (which is irrelevant here: the
//! Rust side calls it, the webview never does).
//!
//! Two quirks handled below:
//!   * quota errors arrive as HTTP 200 with an `error` object — checked before
//!     every parse (`deezer_error`).
//!   * tracks can be missing `readable` / `preview` in some regions.

use super::{deezer_error, http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Playlist, Track};
use serde_json::Value;

const BASE: &str = "https://api.deezer.com";
/// Deezer allows ~50 requests / 5 s. The aggregator's cache keeps us well under
/// it; this token bucket is the backstop.
static RATE: std::sync::OnceLock<std::sync::Mutex<(std::time::Instant, u32)>> = std::sync::OnceLock::new();

fn throttle() {
    use std::time::{Duration, Instant};
    let m = RATE.get_or_init(|| std::sync::Mutex::new((Instant::now(), 0)));
    let mut guard = m.lock().unwrap_or_else(|e| e.into_inner());
    let (ref mut window, ref mut count) = *guard;
    if window.elapsed() > Duration::from_secs(5) {
        *window = Instant::now();
        *count = 0;
    }
    *count += 1;
    if *count > 45 {
        // Small, bounded sleep — never block the runtime for long.
        std::thread::sleep(Duration::from_millis(120));
    }
}

pub struct Deezer;

impl Deezer {
    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        throttle();
        let url = format!("{BASE}{path}");
        let mut req = http_client().get(&url);
        if !query.is_empty() {
            req = req.query(query);
        }
        let resp = req.send().await.map_err(|e| ProviderError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited { retry_after_ms: 1_000 });
        }
        let v: Value = resp.json().await.map_err(|e| ProviderError::Parse(e.to_string()))?;
        if let Some(err) = deezer_error(&v) {
            return Err(err);
        }
        Ok(v)
    }

    fn to_track(t: &Value) -> Option<Track> {
        let id = t.get("id")?.as_i64()?.to_string();
        let title = t.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled");
        let mut track = Track::new("deezer", id.clone(), title);
        track.artist = t
            .get("artist")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        track.artist_id = t
            .get("artist")
            .and_then(|a| a.get("id"))
            .and_then(|v| v.as_i64())
            .map(|a| format!("deezer:{a}"));
        track.album = t
            .get("album")
            .and_then(|a| a.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        track.album_id = t
            .get("album")
            .and_then(|a| a.get("id"))
            .and_then(|v| v.as_i64())
            .map(|a| format!("deezer:{a}"));
        track.duration_ms = t.get("duration").and_then(|v| v.as_u64()).unwrap_or(0) * 1000;
        track.artwork = t
            .get("album")
            .and_then(|a| a.get("cover_xl").or_else(|| a.get("cover_big")).or_else(|| a.get("cover")))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        track.explicit = t
            .get("explicit_lyrics")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        track.isrc = t.get("isrc").and_then(|v| v.as_str()).map(str::to_string);

        match t.get("preview").and_then(|v| v.as_str()) {
            Some(url) if !url.is_empty() => {
                track.audio = AudioKind::Preview;
                track.stream_url = Some(url.to_string());
                track.reason = Some("30-second official preview (Deezer)".into());
            }
            _ => {
                track.audio = AudioKind::Unavailable;
                track.reason = Some("No preview available from the label".into());
            }
        }
        Some(track)
    }
}

impl MusicProvider for Deezer {
    fn id(&self) -> &'static str {
        "deezer"
    }
    fn name(&self) -> &'static str {
        "Deezer"
    }
    fn capability(&self) -> Capability {
        Capability::PreviewOnly
    }
    fn note(&self) -> &'static str {
        "Largest open catalogue (90M+ tracks) for search, artwork and charts. 30-second previews only — full tracks need a Deezer licence."
    }

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            let v = self
                .get("/search/track", &[("q", query.to_string()), ("limit", limit.to_string())])
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn search_artists<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        Box::pin(async move {
            let v = self
                .get("/search/artist", &[("q", query.to_string()), ("limit", limit.to_string())])
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| {
                            let id = a.get("id")?.as_i64()?;
                            Some(Artist {
                                id: format!("deezer:{id}"),
                                provider: "deezer".into(),
                                name: a
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Unknown")
                                    .to_string(),
                                image: a
                                    .get("picture_xl")
                                    .or_else(|| a.get("picture_big"))
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                followers: a.get("nb_fan").and_then(|v| v.as_u64()),
                                genres: Vec::new(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn search_albums<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async move {
            let v = self
                .get("/search/album", &[("q", query.to_string()), ("limit", limit.to_string())])
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_album).collect())
                .unwrap_or_default())
        })
    }

    fn trending(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async move {
            let v = self.get("/chart/0/tracks", &[("limit", limit.to_string())]).await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn artist_tracks(&self, artist_id: &str, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        let id = artist_id.trim_start_matches("deezer:").to_string();
        Box::pin(async move {
            let v = self
                .get(&format!("/artist/{id}/top"), &[("limit", limit.to_string())])
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn album_tracks(&self, album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        let id = album_id.trim_start_matches("deezer:").to_string();
        Box::pin(async move {
            let v = self.get(&format!("/album/{id}"), &[]).await?;
            let album = Self::to_album(&v).ok_or_else(|| ProviderError::Api("album not found".into()))?;
            let tracks = v
                .get("tracks")
                .and_then(|t| t.get("data"))
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default();
            Ok((album, tracks))
        })
    }

    fn playlists(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Playlist>>> {
        Box::pin(async move {
            let v = self.get("/chart/0/playlists", &[("limit", limit.to_string())]).await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let id = p.get("id")?.as_i64()?;
                            Some(Playlist {
                                id: format!("deezer:{id}"),
                                name: p
                                    .get("title")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Playlist")
                                    .to_string(),
                                description: p
                                    .get("description")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                artwork: p
                                    .get("picture_xl")
                                    .or_else(|| p.get("picture_big"))
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                track_count: p
                                    .get("nb_tracks")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32,
                                provider: "deezer".into(),
                                created_at: None,
                                updated_at: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        // Deezer previews are stable public MP3 URLs; re-read the track so an
        // expired/empty preview is reported honestly instead of playing nothing.
        let id = track.provider_id.clone();
        Box::pin(async move {
            let v = self.get(&format!("/track/{id}"), &[]).await?;
            match v.get("preview").and_then(|p| p.as_str()) {
                Some(url) if !url.is_empty() => Ok(StreamTarget {
                    url: url.to_string(),
                    kind: AudioKind::Preview,
                    headers: Vec::new(),
                }),
                _ => Err(ProviderError::Unsupported(
                    "this track has no preview from Deezer".into(),
                )),
            }
        })
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let v = self.get("/chart/0/tracks", &[("limit", "1".into())]).await?;
            if v.get("data").is_some() {
                Ok(())
            } else {
                Err(ProviderError::Parse("unexpected chart payload".into()))
            }
        })
    }
}

impl Deezer {
    fn to_album(a: &Value) -> Option<Album> {
        let id = a.get("id")?.as_i64()?;
        Some(Album {
            id: format!("deezer:{id}"),
            provider: "deezer".into(),
            title: a
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Album")
                .to_string(),
            artist: a
                .get("artist")
                .and_then(|x| x.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            year: None,
            artwork: a
                .get("cover_xl")
                .or_else(|| a.get("cover_big"))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            track_count: a.get("nb_tracks").and_then(|v| v.as_u64()).map(|n| n as u32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_track_is_marked_as_preview_not_full() {
        let v = serde_json::json!({
            "id": 3135556,
            "title": "Harder Better Faster Stronger",
            "duration": 224,
            "preview": "https://cdns-preview-1.dzcdn.net/stream/x.mp3",
            "explicit_lyrics": false,
            "artist": { "id": 27, "name": "Daft Punk" },
            "album": { "id": 302127, "title": "Discovery", "cover_xl": "https://e-cdns/x.jpg" }
        });
        let t = Deezer::craft_track_for_test(&v);
        assert_eq!(t.audio, AudioKind::Preview);
        assert_eq!(t.duration_ms, 224_000);
        assert_eq!(t.id, "deezer:3135556");
        assert!(t.stream_url.unwrap().contains("dzcdn"));
    }

    #[test]
    fn missing_preview_is_unavailable_with_reason() {
        let v = serde_json::json!({ "id": 1, "title": "x", "artist": { "name": "a" } });
        let t = Deezer::craft_track_for_test(&v);
        assert_eq!(t.audio, AudioKind::Unavailable);
        assert!(t.reason.is_some());
    }
}

impl Deezer {
    #[cfg(test)]
    fn craft_track_for_test(v: &Value) -> Track {
        Deezer::to_track(v).expect("track")
    }
}

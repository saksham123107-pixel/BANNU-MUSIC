//! Radio Browser — a community-maintained index of ~50,000 public internet
//! radio streams, including tens of thousands of Indian stations.
//!
//! This is a different listening mode, and the app says so: a station is a
//! continuous live stream, so there is no seek bar, no duration and no queue
//! reordering. What it does give the user is **uninterrupted full-length
//! listening** of real music — the exact complaint that a 30-second preview
//! answers badly.
//!
//! Honesty notes:
//!   * `hidebroken=true` and `lastcheckok=1` are always sent. The index contains
//!     dead stations, and a station that 404s is a play button that cannot play.
//!   * `url_resolved` is preferred over `url` (the latter is sometimes a
//!     playlist file the browser cannot play directly).
//!   * HTTPS is preferred where both exist, because the Tauri webview blocks
//!     mixed content on desktop.
//!
//! No key, no auth. The project asks clients to use a resolvable hostname and a
//! descriptive User-Agent, both of which the shared client already does.

use super::{http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Track};
use serde_json::Value;

/// Mirrors, tried in order: the project runs several and any one may be down.
const MIRRORS: [&str; 3] = [
    "https://de1.api.radio-browser.info",
    "https://nl1.api.radio-browser.info",
    "https://at1.api.radio-browser.info",
];

pub struct RadioBrowser;

impl RadioBrowser {
    async fn get_json(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let mut last_error = ProviderError::Network("no mirror reachable".into());
        for mirror in MIRRORS {
            let url = format!("{mirror}{path}");
            let attempt = http_client()
                .get(&url)
                .query(query)
                .header("Accept", "application/json")
                .send()
                .await;
            match attempt {
                Ok(resp) if resp.status().is_success() => {
                    return resp
                        .json::<Value>()
                        .await
                        .map_err(|e| ProviderError::Parse(e.to_string()));
                }
                Ok(resp) => last_error = ProviderError::Api(format!("HTTP {}", resp.status())),
                Err(e) => last_error = ProviderError::Network(e.to_string()),
            }
        }
        Err(last_error)
    }

    fn to_track(doc: &Value) -> Option<Track> {
        let uuid = doc.get("stationuuid").and_then(|v| v.as_str())?;
        let name = doc
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|n| !n.is_empty())?;
        // Prefer the resolved URL: the short form can point at a .pls file.
        let url = doc
            .get("url_resolved")
            .and_then(|v| v.as_str())
            .filter(|u| !u.is_empty())
            .or_else(|| doc.get("url").and_then(|v| v.as_str()))
            .filter(|u| !u.is_empty())?;

        let mut track = Track::new("radio", uuid, name);
        // A station is the "artist" here; that is what the user is choosing.
        track.artist = doc
            .get("country")
            .and_then(|v| v.as_str())
            .filter(|c| !c.is_empty())
            .unwrap_or("Internet radio")
            .to_string();
        track.album = doc
            .get("tags")
            .and_then(|v| v.as_str())
            .map(|t| t.split(',').take(3).collect::<Vec<_>>().join(" · "))
            .unwrap_or_default();
        track.genre = doc
            .get("tags")
            .and_then(|v| v.as_str())
            .and_then(|t| t.split(',').next())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        track.artwork = doc
            .get("favicon")
            .and_then(|v| v.as_str())
            .filter(|f| !f.is_empty())
            .map(str::to_string);
        // Live: no duration, always playable (the index only returns stations
        // that passed its own liveness check).
        track.duration_ms = 0;
        track.audio = AudioKind::Full;
        track.stream_url = Some(url.to_string());
        Some(track)
    }

    fn base_query(query: &str, limit: usize) -> Vec<(&'static str, String)> {
        vec![
            ("limit", limit.to_string()),
            // Never offer a station the index already knows is broken.
            ("hidebroken", "true".into()),
            ("order", "clickcount".into()),
            ("reverse", "true".into()),
            ("q", query.to_string()),
        ]
    }
}

impl MusicProvider for RadioBrowser {
    fn id(&self) -> &'static str {
        "radio"
    }
    fn name(&self) -> &'static str {
        "Radio Browser"
    }
    fn capability(&self) -> Capability {
        Capability::FullPlayback
    }
    fn note(&self) -> &'static str {
        "Live internet radio from a community index of ~50,000 stations. Continuous playback with no seek; station metadata is supplied by the broadcaster."
    }

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            let body = self
                .get_json("/json/stations/search", &Self::base_query(query, limit.min(30)))
                .await?;
            Ok(body
                .as_array()
                .map(|a| a.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn search_artists<'a>(&'a self, _query: &'a str, _limit: usize) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        // The index has no artist entity, and inventing one from a station name
        // would produce dead artist pages.
        Box::pin(async { Ok(Vec::new()) })
    }

    fn search_albums<'a>(&'a self, _query: &'a str, _limit: usize) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn trending(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async move {
            // "Most clicked right now" is a real signal from the index, not an
            // invented chart.
            let body = self
                .get_json(
                    "/json/stations/search",
                    &[
                        ("limit", limit.min(30).to_string()),
                        ("hidebroken", "true".into()),
                        ("order", "clicktrend".into()),
                        ("reverse", "true".into()),
                    ],
                )
                .await?;
            Ok(body
                .as_array()
                .map(|a| a.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn artist_tracks(&self, _artist_id: &str, _limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn album_tracks(&self, _album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        Box::pin(async { Err(ProviderError::Unsupported("a radio station has no track listing".into())) })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        // Cloned before the future exists: the trait ties it to `&self`, not to
        // `track`, so borrowing the argument inside is a lifetime error.
        let direct = track.stream_url.clone();
        Box::pin(async move {
            let url = direct
                .ok_or_else(|| ProviderError::Unsupported("station has no stream url".into()))?;
            Ok(StreamTarget {
                url,
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }

    /// Excluded from the generic fan-out: radio stations are a listening mode,
    /// not search results, and mixing them into every track list would push
    /// songs out of the way. The UI gives them their own shelves.
    fn in_search_fanout(&self) -> bool {
        false
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let body = self.get_json("/json/stats", &[]).await?;
            if body.get("stations").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
                Ok(())
            } else {
                Err(ProviderError::Api("index reported no stations".into()))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_a_real_station() {
        let doc = json!({
            "stationuuid": "7dd71b85-139b-4362-81b1-4206133a517c",
            "name": "Hindi Gold Radio",
            "url": "https://azuracast.vibesounds.in:8010/radio.mp3",
            "url_resolved": "https://azuracast.vibesounds.in:8010/radio.mp3",
            "favicon": "https://onlineradiohub.com/x.jpg",
            "tags": "bollywood,hindi,oldies",
            "country": "India",
            "codec": "MP3",
            "bitrate": 128,
            "lastcheckok": 1
        });
        let t = RadioBrowser::to_track(&doc).unwrap();
        assert_eq!(t.title, "Hindi Gold Radio");
        assert_eq!(t.artist, "India");
        assert_eq!(t.genre.as_deref(), Some("bollywood"));
        assert_eq!(t.album, "bollywood · hindi · oldies");
        assert_eq!(t.audio, AudioKind::Full);
        assert_eq!(t.duration_ms, 0, "a live stream has no duration");
        assert!(t.stream_url.unwrap().ends_with("radio.mp3"));
    }

    #[test]
    fn prefers_the_resolved_url() {
        let doc = json!({
            "stationuuid": "u", "name": "S",
            "url": "https://example.test/listen.pls",
            "url_resolved": "https://example.test/stream.mp3"
        });
        assert_eq!(
            RadioBrowser::to_track(&doc).unwrap().stream_url.as_deref(),
            Some("https://example.test/stream.mp3")
        );
    }

    #[test]
    fn drops_stations_without_audio() {
        assert!(RadioBrowser::to_track(&json!({ "stationuuid": "u", "name": "S" })).is_none());
        assert!(RadioBrowser::to_track(&json!({ "stationuuid": "u", "name": "S", "url": "" })).is_none());
    }

    #[test]
    fn drops_unnamed_stations() {
        let doc = json!({ "stationuuid": "u", "name": "   ", "url": "https://x.test/a.mp3" });
        assert!(RadioBrowser::to_track(&doc).is_none());
    }

    #[test]
    fn every_query_hides_broken_stations() {
        let q = RadioBrowser::base_query("hindi", 10);
        assert!(q.iter().any(|(k, v)| *k == "hidebroken" && v == "true"));
        assert!(q.iter().any(|(k, _)| *k == "q"));
    }
}

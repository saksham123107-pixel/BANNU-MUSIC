//! iTunes Search API — a huge, official catalogue (including extensive Indian
//! regional music) with 30-second previews and 600px artwork. No key, no auth,
//! and the largest coverage for Bollywood/Punjabi/Tamil/Telugu metadata.
//!
//! The endpoint is designed for search (20-ish results per page), so it is used
//! for search/albums/artist lookups, not for browsing.

use super::{http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Track};
use serde_json::Value;

const BASE: &str = "https://itunes.apple.com";

pub struct ITunes;

impl ITunes {
    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let url = format!("{BASE}{path}");
        let resp = http_client()
            .get(&url)
            .query(query)
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited { retry_after_ms: 3_000 });
        }
        if !resp.status().is_success() {
            return Err(ProviderError::Api(format!("HTTP {}", resp.status())));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))
    }

    fn to_track(t: &Value) -> Option<Track> {
        let id = t.get("trackId")?.as_i64()?.to_string();
        let mut track = Track::new(
            "itunes",
            id,
            t.get("trackName").and_then(|v| v.as_str()).unwrap_or("Untitled"),
        );
        track.artist = t
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        track.album = t
            .get("collectionName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        track.album_id = t.get("collectionId").and_then(|v| v.as_i64()).map(|c| format!("itunes:{c}"));
        track.duration_ms = t.get("trackTimeMillis").and_then(|v| v.as_u64()).unwrap_or(0);
        track.genre = t.get("primaryGenreName").and_then(|v| v.as_str()).map(str::to_string);
        track.year = t
            .get("releaseDate")
            .and_then(|v| v.as_str())
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        // artworkUrl100 can be upscaled by swapping the size suffix.
        track.artwork = t
            .get("artworkUrl100")
            .and_then(|v| v.as_str())
            .map(|u| u.replace("100x100", "600x600"));
        track.explicit = t
            .get("collectionExplicitness")
            .and_then(|v| v.as_str())
            .map(|e| e == "explicit")
            .unwrap_or(false);
        match t.get("previewUrl").and_then(|v| v.as_str()) {
            Some(url) if !url.is_empty() => {
                track.audio = AudioKind::Preview;
                track.stream_url = Some(url.to_string());
                track.reason = Some("30-second official preview (iTunes)".into());
            }
            _ => {
                track.audio = AudioKind::Unavailable;
                track.reason = Some("No preview available from the label".into());
            }
        }
        Some(track)
    }

    fn to_album(c: &Value) -> Option<Album> {
        let id = c.get("collectionId")?.as_i64()?;
        Some(Album {
            id: format!("itunes:{id}"),
            provider: "itunes".into(),
            title: c
                .get("collectionName")
                .and_then(|v| v.as_str())
                .unwrap_or("Album")
                .to_string(),
            artist: c
                .get("artistName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            year: c
                .get("releaseDate")
                .and_then(|v| v.as_str())
                .and_then(|d| d.get(0..4))
                .and_then(|y| y.parse::<i32>().ok()),
            artwork: c
                .get("artworkUrl100")
                .and_then(|v| v.as_str())
                .map(|u| u.replace("100x100", "600x600")),
            track_count: c.get("trackCount").and_then(|v| v.as_u64()).map(|n| n as u32),
        })
    }
}

impl MusicProvider for ITunes {
    fn id(&self) -> &'static str {
        "itunes"
    }
    fn name(&self) -> &'static str {
        "iTunes Store"
    }
    fn capability(&self) -> Capability {
        Capability::PreviewOnly
    }
    fn note(&self) -> &'static str {
        "Official Apple catalogue — best coverage for Indian regional music. Metadata + 30-second previews."
    }

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/search",
                    &[
                        ("term", query.to_string()),
                        ("media", "music".into()),
                        ("entity", "song".into()),
                        ("limit", limit.to_string()),
                    ],
                )
                .await?;
            Ok(v.get("results")
                .and_then(|r| r.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn search_artists<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/search",
                    &[
                        ("term", query.to_string()),
                        ("media", "music".into()),
                        ("entity", "musicArtist".into()),
                        ("limit", limit.to_string()),
                    ],
                )
                .await?;
            Ok(v.get("results")
                .and_then(|r| r.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| {
                            let name = a.get("artistName").and_then(|v| v.as_str())?;
                            let id = a
                                .get("artistId")
                                .and_then(|v| v.as_i64())
                                .map(|i| i.to_string())
                                .unwrap_or_else(|| name.to_string());
                            Some(Artist {
                                id: format!("itunes:{id}"),
                                provider: "itunes".into(),
                                name: name.to_string(),
                                image: None,
                                followers: None,
                                genres: a
                                    .get("primaryGenreName")
                                    .and_then(|v| v.as_str())
                                    .map(|g| vec![g.to_string()])
                                    .unwrap_or_default(),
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
                .get(
                    "/search",
                    &[
                        ("term", query.to_string()),
                        ("media", "music".into()),
                        ("entity", "album".into()),
                        ("limit", limit.to_string()),
                    ],
                )
                .await?;
            Ok(v.get("results")
                .and_then(|r| r.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_album).collect())
                .unwrap_or_default())
        })
    }

    fn trending(&self, _limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        // The Search API has no charts endpoint (that is the paid RSS feed), so
        // discovery for this provider comes from search terms instead of
        // pretending to have a chart.
        Box::pin(async { Ok(Vec::new()) })
    }

    fn artist_tracks(&self, artist_id: &str, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        let id = artist_id.trim_start_matches("itunes:").to_string();
        Box::pin(async move {
            let v = self
                .get(
                    "/lookup",
                    &[
                        ("id", id),
                        ("entity", "song".into()),
                        ("limit", limit.to_string()),
                    ],
                )
                .await?;
            Ok(v.get("results")
                .and_then(|r| r.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn album_tracks(&self, album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        let id = album_id.trim_start_matches("itunes:").to_string();
        Box::pin(async move {
            let v = self
                .get("/lookup", &[("id", id), ("entity", "song".into())])
                .await?;
            let results = v
                .get("results")
                .and_then(|r| r.as_array())
                .cloned()
                .unwrap_or_default();
            let album = results
                .iter()
                .find(|r| r.get("wrapperType").and_then(|w| w.as_str()) == Some("collection"))
                .and_then(Self::to_album)
                .ok_or_else(|| ProviderError::Api("album not found".into()))?;
            let tracks = results
                .iter()
                .filter(|r| r.get("wrapperType").and_then(|w| w.as_str()) == Some("track"))
                .filter_map(Self::to_track)
                .collect();
            Ok((album, tracks))
        })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        let id = track.provider_id.clone();
        Box::pin(async move {
            let v = self
                .get("/lookup", &[("id", id), ("entity", "song".into())])
                .await?;
            let first = v
                .get("results")
                .and_then(|r| r.as_array())
                .and_then(|arr| arr.first())
                .cloned()
                .ok_or_else(|| ProviderError::Api("track not found".into()))?;
            match first.get("previewUrl").and_then(|p| p.as_str()) {
                Some(url) if !url.is_empty() => Ok(StreamTarget {
                    url: url.to_string(),
                    kind: AudioKind::Preview,
                    headers: Vec::new(),
                }),
                _ => Err(ProviderError::Unsupported("no preview for this track".into())),
            }
        })
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/search",
                    &[("term".into(), "test".into()), ("limit".into(), "1".into())],
                )
                .await?;
            if v.get("results").is_some() {
                Ok(())
            } else {
                Err(ProviderError::Parse("unexpected payload".into()))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscales_artwork_and_marks_preview() {
        let v = serde_json::json!({
            "wrapperType": "track",
            "trackId": 1440833098,
            "trackName": "Kesariya",
            "artistName": "Pritam",
            "collectionName": "Brahmastra",
            "collectionId": 1440833060,
            "trackTimeMillis": 268000,
            "primaryGenreName": "Bollywood",
            "releaseDate": "2022-09-09T07:00:00Z",
            "artworkUrl100": "https://is1/music/100x100bb.jpg",
            "previewUrl": "https://audio-ssl.itunes.apple.com/x.m4a"
        });
        let t = ITunes::to_track(&v).unwrap();
        assert_eq!(t.artwork.as_deref(), Some("https://is1/music/600x600bb.jpg"));
        assert_eq!(t.audio, AudioKind::Preview);
        assert_eq!(t.year, Some(2022));
        assert_eq!(t.id, "itunes:1440833098");
    }
}

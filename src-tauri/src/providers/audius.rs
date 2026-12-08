//! Audius — full-length, authorised streaming from the Open Audio Protocol.
//!
//! This is the only network provider here that gives *complete* songs rather
//! than previews: artists upload their own audio and the protocol serves it.
//! `/v1/tracks/{id}/stream` 302-redirects to an MP3 on a content node and
//! supports Range requests, so seeking works.
//!
//! Auth is optional. Without a key we stay anonymous (lower rate limit but
//! functional); an `AUDIUS_API_KEY` pasted into Settings raises the limit. The
//! key is read from the database, never from the frontend.

use super::{http_client, Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Playlist, Track};
use serde_json::Value;

const BASE: &str = "https://api.audius.co/v1";
/// Public discovery host, used to find a healthy API endpoint. Audius runs a
/// pool of nodes and asks clients to discover one.
const DISCOVERY: &str = "https://api.audius.co";

pub struct Audius {
    api_key: Option<String>,
}

impl Audius {
    pub fn new(api_key: Option<String>) -> Self {
        Audius { api_key }
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(k) if !k.trim().is_empty() => req.header("x-api-key", k.trim()),
            _ => req,
        }
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let url = format!("{BASE}{path}");
        let mut req = self.auth(http_client().get(&url));
        if !query.is_empty() {
            req = req.query(query);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        let status = resp.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited { retry_after_ms: 1_000 });
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let body: String = body.chars().take(200).collect();
            return Err(ProviderError::Api(format!("HTTP {status}: {body}")));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))
    }

    /// The web CDN host for artwork; Audius stores several sizes.
    fn artwork(t: &Value) -> Option<String> {
        let p = t.get("artwork")?;
        p.get("480x480")
            .or_else(|| p.get("150x150"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }

    fn to_track(t: &Value) -> Option<Track> {
        let id = t.get("id").and_then(|v| v.as_str())?;
        let streamable = t.get("is_streamable").and_then(|v| v.as_bool()).unwrap_or(true);
        let mut track = Track::new("audius", id, t.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled"));
        if let Some(user) = t.get("user") {
            track.artist = user.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            track.artist_id = user.get("id").and_then(|v| v.as_str()).map(|s| format!("audius:{s}"));
        }
        track.duration_ms = t
            .get("duration")
            .and_then(|v| v.as_u64())
            .map(|s| s * 1000)
            .unwrap_or(0);
        track.artwork = Self::artwork(t);
        track.genre = t.get("genre").and_then(|v| v.as_str()).map(str::to_string);
        track.album = t
            .get("album_backlink")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        track.explicit = t
            .get("is_delete")
            .and_then(|v| v.as_bool())
            .map(|_| false)
            .unwrap_or(false)
            || t.get("access")
            .and_then(|a| a.get("stream"))
            .and_then(|v| v.as_bool())
            .map(|s| !s)
            .unwrap_or(false);
        if streamable {
            track.audio = AudioKind::Full;
            track.stream_url = Some(format!("{BASE}/tracks/{id}/stream"));
        } else {
            track.audio = AudioKind::Unavailable;
            track.reason = Some("Artist has not enabled streaming for this track".into());
        }
        Some(track)
    }

    fn to_artist(u: &Value) -> Option<Artist> {
        let id = u.get("id").and_then(|v| v.as_str())?;
        Some(Artist {
            id: format!("audius:{id}"),
            provider: "audius".into(),
            name: u
                .get("name")
                .or_else(|| u.get("handle"))
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string(),
            image: u
                .get("profile_picture")
                .and_then(|p| p.get("480x480").or_else(|| p.get("150x150")))
                .and_then(|v| v.as_str())
                .map(str::to_string),
            followers: u.get("follower_count").and_then(|v| v.as_u64()),
            genres: Vec::new(),
        })
    }
}

impl MusicProvider for Audius {
    fn id(&self) -> &'static str {
        "audius"
    }
    fn name(&self) -> &'static str {
        "Audius"
    }
    fn capability(&self) -> Capability {
        Capability::FullPlayback
    }
    fn note(&self) -> &'static str {
        "Open Audio Protocol — artists publish licensed, streamable audio. Full songs."
    }

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/tracks/search",
                    &[("query", query.to_string()), ("limit", limit.to_string())],
                )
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
                .get(
                    "/users/search",
                    &[("query", query.to_string()), ("limit", limit.to_string())],
                )
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_artist).collect())
                .unwrap_or_default())
        })
    }

    fn search_albums<'a>(&'a self, query: &'a str, limit: usize) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/playlists/search",
                    &[("query", query.to_string()), ("limit", limit.to_string())],
                )
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let id = p.get("id").and_then(|v| v.as_str())?;
                            Some(Album {
                                id: format!("audius:{id}"),
                                provider: "audius".into(),
                                title: p
                                    .get("playlist_name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Playlist")
                                    .to_string(),
                                artist: p
                                    .get("user")
                                    .and_then(|u| u.get("name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                year: None,
                                artwork: p
                                    .get("artwork")
                                    .and_then(|a| a.get("480x480"))
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                track_count: p
                                    .get("track_count")
                                    .and_then(|v| v.as_u64())
                                    .map(|n| n as u32),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn trending(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async move {
            let v = self
                .get(
                    "/tracks/trending",
                    &[("time", "week".to_string()), ("limit", limit.to_string())],
                )
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn artist_tracks(&self, artist_id: &str, limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        let id = artist_id.trim_start_matches("audius:").to_string();
        Box::pin(async move {
            let v = self
                .get(
                    &format!("/users/{id}/tracks"),
                    &[("limit", limit.to_string())],
                )
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default())
        })
    }

    fn album_tracks(&self, album_id: &str) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        let id = album_id.trim_start_matches("audius:").to_string();
        Box::pin(async move {
            let v = self.get(&format!("/playlists/{id}"), &[]).await?;
            let p = v.get("data").cloned().unwrap_or(Value::Null);
            let album = Album {
                id: format!("audius:{id}"),
                provider: "audius".into(),
                title: p
                    .get("playlist_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Playlist")
                    .to_string(),
                artist: p
                    .get("user")
                    .and_then(|u| u.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                year: None,
                artwork: p
                    .get("artwork")
                    .and_then(|a| a.get("480x480"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                track_count: p
                    .get("track_count")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as u32),
            };
            let tracks = p
                .get("tracks")
                .and_then(|t| t.as_array())
                .map(|arr| arr.iter().filter_map(Self::to_track).collect())
                .unwrap_or_default();
            Ok((album, tracks))
        })
    }

    fn playlists(&self, limit: usize) -> super::BoxFut<'_, Result<Vec<Playlist>>> {
        Box::pin(async move {
            let v = self
                .get("/playlists/trending", &[("limit", limit.to_string())])
                .await?;
            Ok(v.get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let id = p.get("id").and_then(|v| v.as_str())?;
                            Some(Playlist {
                                id: format!("audius:{id}"),
                                name: p
                                    .get("playlist_name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Playlist")
                                    .to_string(),
                                description: p
                                    .get("description")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                artwork: p
                                    .get("artwork")
                                    .and_then(|a| a.get("480x480"))
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string),
                                track_count: p
                                    .get("track_count")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0) as u32,
                                provider: "audius".into(),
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
        let id = track.provider_id.clone();
        Box::pin(async move {
            // Confirm playability with the API rather than trusting a cached
            // flag: artists can disable streaming at any time.
            let v = self.get(&format!("/tracks/{id}"), &[]).await?;
            let t = v.get("data").ok_or_else(|| ProviderError::Api("track not found".into()))?;
            let streamable = t.get("is_streamable").and_then(|v| v.as_bool()).unwrap_or(false);
            if !streamable {
                return Err(ProviderError::Unsupported(
                    "artist has not enabled streaming for this track".into(),
                ));
            }
            Ok(StreamTarget {
                url: format!("{BASE}/tracks/{id}/stream"),
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }

    fn health(&self) -> super::BoxFut<'_, Result<()>> {
        Box::pin(async move {
            let resp = self
                .auth(http_client().get(DISCOVERY))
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

    #[test]
    fn maps_a_streamable_track() {
        let v = serde_json::json!({
            "id": "D7KyD",
            "title": "Genesis",
            "duration": 184,
            "is_streamable": true,
            "genre": "Electronic",
            "user": { "id": "nlGNe", "name": "RAC" },
            "artwork": { "480x480": "https://cdn/x.jpg", "150x150": "https://cdn/s.jpg" }
        });
        let t = Audius::to_track(&v).expect("track");
        assert_eq!(t.id, "audius:D7KyD");
        assert_eq!(t.audio, AudioKind::Full);
        assert_eq!(t.duration_ms, 184_000);
        assert_eq!(t.artist, "RAC");
        assert_eq!(t.artwork.as_deref(), Some("https://cdn/x.jpg"));
    }

    #[test]
    fn non_streamable_becomes_unavailable_with_a_reason() {
        let v = serde_json::json!({
            "id": "x", "title": "T", "is_streamable": false, "user": { "name": "A" }
        });
        let t = Audius::to_track(&v).unwrap();
        assert_eq!(t.audio, AudioKind::Unavailable);
        assert!(t.reason.unwrap().contains("streaming"));
    }
}

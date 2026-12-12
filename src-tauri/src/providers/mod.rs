//! The provider contract.
//!
//! Every music source is an adapter behind this trait, so the aggregator, cache
//! and UI never care where a result came from. Providers are deliberately
//! *asynchronous but not generic*: `async fn` in traits is stable since Rust
//! 1.75, which keeps the implementations readable.

pub mod archive;
pub mod audius;
pub mod deezer;
pub mod itunes;
pub mod local;
pub mod lyrics;
pub mod openverse;
pub mod radio;
pub mod ytdlp;

use crate::models::{Album, Artist, Playlist, Track};
use std::future::Future;
use std::pin::Pin;

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("network error: {0}")]
    Network(String),
    #[error("provider returned an error: {0}")]
    Api(String),
    #[error("rate limited (retry after {retry_after_ms} ms)")]
    RateLimited { retry_after_ms: u64 },
    #[error("not supported by this provider: {0}")]
    Unsupported(String),
    #[error("authentication required")]
    AuthRequired,
    #[error("could not parse provider response: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, ProviderError>;

/// What a provider can actually do. The UI reads this to decide whether to show
/// a play button or a "30-second preview" badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    /// Authorised full-length playback.
    FullPlayback,
    /// Official previews only.
    PreviewOnly,
    /// Metadata and artwork, nothing playable.
    MetadataOnly,
    /// Local files on this device.
    LocalFiles,
}

impl Capability {
    pub fn as_str(self) -> &'static str {
        match self {
            Capability::FullPlayback => "full",
            Capability::PreviewOnly => "preview",
            Capability::MetadataOnly => "metadata",
            Capability::LocalFiles => "local",
        }
    }
}

/// A resolved playback target: the URL handed to the audio element, plus what
/// kind of audio it is, so the UI can label a 30-second clip honestly.
#[derive(Debug, Clone)]
pub struct StreamTarget {
    pub url: String,
    pub kind: crate::models::AudioKind,
    /// Some providers (Audius) need no header; others do. Kept for future
    /// token providers whose streams must be fetched with a bearer token.
    pub headers: Vec<(String, String)>,
}

pub trait MusicProvider: Send + Sync {
    /// Stable id used in track ids and the database (`"audius"`, `"deezer"`, …).
    fn id(&self) -> &'static str;
    /// Human name shown in Settings.
    fn name(&self) -> &'static str;
    fn capability(&self) -> Capability;
    /// One-line explanation of the licence situation, shown in Settings.
    fn note(&self) -> &'static str;

    fn search_tracks<'a>(&'a self, query: &'a str, limit: usize) -> BoxFut<'a, Result<Vec<Track>>>;
    fn search_artists<'a>(&'a self, query: &'a str, limit: usize) -> BoxFut<'a, Result<Vec<Artist>>>;
    fn search_albums<'a>(&'a self, query: &'a str, limit: usize) -> BoxFut<'a, Result<Vec<Album>>>;
    fn trending(&self, limit: usize) -> BoxFut<'_, Result<Vec<Track>>>;
    fn artist_tracks(&self, artist_id: &str, limit: usize) -> BoxFut<'_, Result<Vec<Track>>>;
    fn album_tracks(&self, album_id: &str) -> BoxFut<'_, Result<(Album, Vec<Track>)>>;
    /// Playlists the provider publishes (editorial/charts). Default: none.
    fn playlists(&self, _limit: usize) -> BoxFut<'_, Result<Vec<Playlist>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Turn a track into something the audio element can play. Only called when
    /// the user presses play, so search stays cheap.
    fn resolve_stream(&self, track: &Track) -> BoxFut<'_, Result<StreamTarget>>;

    /// Cheap liveness probe used by Settings ("Connected" badge).
    fn health(&self) -> BoxFut<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    /// Whether this provider joins the aggregator's *generic* text search.
    ///
    /// Most providers are cheap — one HTTP call — and belong in every search.
    /// Internet Archive is not: an item is an album, so producing track results
    /// costs one metadata request per item, and Home fires about eleven
    /// searches. Providers that return `false` are queried deliberately instead:
    /// by their own Home/Explore shelf and by the `search` command's explicit,
    /// time-boxed merge.
    fn in_search_fanout(&self) -> bool {
        true
    }
}

/// Shared HTTP client: one pool, gzip, a sane UA and a hard timeout so a dead
/// provider can never hang a search.
pub fn http_client() -> reqwest::Client {
    static ONCE: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("JustMusic/1.0 (+https://github.com/saksham123107-pixel/BANNU-MUSIC)")
            .timeout(std::time::Duration::from_secs(12))
            .connect_timeout(std::time::Duration::from_secs(6))
            .pool_max_idle_per_host(4)
            .build()
            .expect("reqwest client")
    })
    .clone()
}

/// Deezer answers quota errors with HTTP 200 + `{"error": {...}}`, so every
/// response must be checked for that key before parsing. Returns `Some` when the
/// payload is an error.
pub fn deezer_error(value: &serde_json::Value) -> Option<ProviderError> {
    let err = value.get("error")?;
    // Deezer's quota response has type "Exception" and the real cause in
    // `message` ("Quota limit exceeded"), with code 4. Checking only `type`
    // would misclassify rate limiting as a fatal API error and skip the
    // backoff, so all three fields are inspected.
    let kind = err.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let msg = err.get("message").and_then(|v| v.as_str()).unwrap_or("unknown error");
    let code = err.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
    let lowered = format!("{kind} {msg}").to_lowercase();
    let is_quota = code == 4
        || lowered.contains("quota")
        || lowered.contains("limit exceeded")
        || lowered.contains("too many requests");
    if is_quota {
        Some(ProviderError::RateLimited { retry_after_ms: 1_500 })
    } else {
        Some(ProviderError::Api(format!("{kind}: {msg}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deezer_quota_is_detected_as_rate_limit() {
        let v = serde_json::json!({ "error": { "type": "Exception", "message": "Quota limit exceeded" } });
        match deezer_error(&v) {
            Some(ProviderError::RateLimited { .. }) => {}
            other => panic!("expected rate limit, got {other:?}"),
        }
    }

    #[test]
    fn hard_api_errors_are_not_treated_as_rate_limits() {
        let v = serde_json::json!({ "error": { "type": "DataException", "message": "no data", "code": 800 } });
        assert!(matches!(deezer_error(&v), Some(ProviderError::Api(_))));
    }

    #[test]
    fn non_error_payloads_pass_through() {
        let v = serde_json::json!({ "data": [] });
        assert!(deezer_error(&v).is_none());
    }
}

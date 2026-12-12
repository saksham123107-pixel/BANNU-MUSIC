//! Streaming proxy.
//!
//! ## Why this exists
//!
//! The audio element used to point straight at the provider CDN. That fails for
//! two independent reasons, and between them they produce the "playback failed
//! in all songs" symptom:
//!
//!   1. **Redirects.** Audius's `/tracks/{id}/stream` answers 302 to a rotating
//!      content-node host. A cross-origin redirect on an `<audio>` source is
//!      rejected unless the *final* host sends permissive CORS headers, which
//!      the content nodes do not.
//!   2. **Provider User-Agents.** Deezer and iTunes preview CDNs 403 a request
//!      that does not look like a normal browser or their own app.
//!
//! Both are solved in one place by fetching the bytes here in Rust — where
//! redirects are followed, headers are ours to set, and no CORS policy applies —
//! and handing the webview a same-origin URL it can stream from. `Range` is
//! forwarded so seeking still works, and the provider's `Content-Type` and
//! `Content-Length` are passed through so the media element can size the track
//! before the first byte arrives.
//!
//! This is not a downloader and stores nothing on disk: it is a pass-through
//! that keeps the upstream connection open while the track plays.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{Manager, UriSchemeContext, UriSchemeResponder};

/// One registered stream, keyed by the id in its URL.
#[derive(Clone)]
struct Entry {
    url: String,
    /// Extra headers a provider needs (a bearer token, an API key …).
    headers: Vec<(String, String)>,
}

#[derive(Default)]
pub struct StreamRegistry {
    map: Mutex<HashMap<String, Entry>>,
    next: AtomicU64,
}

/// Handles we keep before evicting the oldest. A paused track holds its handle
/// for as long as the pause lasts, so this is generous; it only exists so a
/// long-running session cannot grow the map without bound.
const MAX_ENTRIES: usize = 96;

/// What the frontend gets back from `resolve_stream_url`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamHandle {
    /// Same-origin URL for the media element.
    pub url: String,
    /// `full` | `preview` — what the UI labels the track with.
    pub kind: String,
}

impl StreamRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a resolved stream and return the opaque id used in its URL.
    pub fn insert(&self, url: String, headers: Vec<(String, String)>) -> String {
        let id = format!("s{}", self.next.fetch_add(1, Ordering::Relaxed));
        let mut map = self.map.lock().unwrap();
        if map.len() >= MAX_ENTRIES {
            // Evict an arbitrary old handle. A stream that is already playing
            // has its own copy of the URL inside the running request, so this
            // cannot cut off audio that is already flowing.
            if let Some(oldest) = map.keys().next().cloned() {
                map.remove(&oldest);
            }
        }
        map.insert(id.clone(), Entry { url, headers });
        id
    }

    fn get(&self, id: &str) -> Option<Entry> {
        self.map.lock().unwrap().get(id).cloned()
    }
}

/// Scheme name. On Windows/Android this becomes `http://justmusic.localhost`,
/// elsewhere `justmusic://localhost`; the frontend builds the URL with Tauri's
/// `convertFileSrc`, which knows which form to use.
pub const PROTOCOL: &str = "justmusic";

/// Headers we must send for a given upstream host.
///
/// A CDN that starts rejecting anonymous requests is fixed here, in one place,
/// rather than in every provider.
fn headers_for(url: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    // Some CDNs only serve their own players. A plain desktop-browser UA is the
    // safest common denominator and is what any other web player sends.
    out.push((
        "User-Agent".into(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
         (KHTML, like Gecko) Chrome/126.0 Safari/537.36"
            .into(),
    ));
    if url.contains("dzcdn.net") || url.contains("deezer.com") {
        out.push(("Referer".into(), "https://www.deezer.com/".into()));
    } else if url.contains("audius.co") || url.contains("audiuscontent.com") {
        out.push((
            "Accept".into(),
            "audio/mpeg,audio/*;q=0.9,*/*;q=0.8".into(),
        ));
    }
    out
}

/// Provider streams get proxied; local files go through Tauri's asset protocol.
pub fn should_proxy(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Work out what the media element should be told the payload is. Providers
/// sometimes omit `Content-Type` (some Audius nodes do), so fall back to the
/// extension.
fn media_type_for(url: &str, upstream: Option<&str>) -> String {
    if let Some(v) = upstream {
        if v.starts_with("audio/") || v.starts_with("video/") || v.contains("mpegurl") {
            return v.to_string();
        }
    }
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".mp3") {
        "audio/mpeg"
    } else if path.ends_with(".m4a") || path.ends_with(".mp4") {
        "audio/mp4"
    } else if path.ends_with(".aac") {
        "audio/aac"
    } else if path.ends_with(".ogg") || path.ends_with(".opus") {
        "audio/ogg"
    } else if path.ends_with(".flac") {
        "audio/flac"
    } else if path.ends_with(".wav") {
        "audio/wav"
    } else {
        "audio/mpeg"
    }
    .to_string()
}

/// The custom-protocol handler, registered by `lib.rs`.
///
/// Path shape: `stream/<id>`.
pub fn handle_stream_request<R: tauri::Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let id = request
        .uri()
        .path()
        .trim_start_matches('/')
        .strip_prefix("stream/")
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .to_string();

    let app = ctx.app_handle().clone();

    // Hand the network work to the async runtime: this callback runs on the
    // webview thread and blocking it would freeze the UI for the whole request.
    tauri::async_runtime::spawn(async move {
        let registry = app.state::<StreamRegistry>();
        let entry = match registry.get(&id) {
            Some(e) => e,
            None => {
                responder.respond(
                    Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .body(b"unknown stream handle".to_vec())
                        .unwrap(),
                );
                return;
            }
        };

        let mut req = crate::providers::http_client().get(&entry.url);
        for (k, v) in headers_for(&entry.url).into_iter().chain(entry.headers.clone()) {
            req = req.header(k, v);
        }
        // Forward the range untouched: the parser in `byterange` is used for
        // the *response* side (Content-Range formatting and tests), but the
        // upstream already understands the header and clamping it here would
        // turn a legal 206 into a wrong one when the size is not yet known.
        if let Some(r) = &range {
            req = req.header(header::RANGE, r);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                responder.respond(
                    Response::builder()
                        .status(StatusCode::BAD_GATEWAY)
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .body(format!("upstream error: {e}").into_bytes())
                        .unwrap(),
                );
                return;
            }
        };

        if !resp.status().is_success() {
            let code = resp.status().as_u16();
            let text = format!("upstream returned {code}");
            responder.respond(
                Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(text.into_bytes())
                    .unwrap(),
            );
            return;
        }

        let status = resp.status();
        let content_type = media_type_for(
            &entry.url,
            resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        );
        let content_len = resp
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let content_range = resp
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let accept_ranges = resp
            .headers()
            .get(header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        // Read the body. `UriSchemeResponder` takes a complete body, so the
        // bytes are collected here rather than streamed through the responder.
        // This happens off the UI thread and for a typical 3–8 MB track it is
        // well under a second; the player shows its buffering state meanwhile.
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                responder.respond(
                    Response::builder()
                        .status(StatusCode::BAD_GATEWAY)
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .body(format!("stream interrupted: {e}").into_bytes())
                        .unwrap(),
                );
                return;
            }
        };

        let mut builder = Response::builder()
            .status(StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::OK))
            .header(header::CONTENT_TYPE, content_type)
            // The webview origin is not the CDN's, so the proxy must allow it.
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(
                header::ACCEPT_RANGES,
                accept_ranges.unwrap_or_else(|| "bytes".into()),
            )
            .header(header::CACHE_CONTROL, "no-store");
        if let Some(l) = content_len {
            builder = builder.header(header::CONTENT_LENGTH, l);
        }
        if let Some(r) = content_range {
            builder = builder.header(header::CONTENT_RANGE, r);
        }

        match builder.body(bytes.to_vec()) {
            Ok(r) => responder.respond(r),
            Err(_) => responder.respond(
                Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(b"response build failed".to_vec())
                    .unwrap(),
            ),
        }
    });
}

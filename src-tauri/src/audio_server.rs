//! Loopback audio server.
//!
//! ## Why this replaced the custom-protocol handler
//!
//! v1.0.11 and v1.0.12 served provider audio through a Tauri custom protocol
//! (`justmusic://`). The media element rejected every URL with
//! `MEDIA_ERR_SRC_NOT_SUPPORTED`, on a build where the providers, the search
//! and the UI all worked. The protocol was registered, the CSP allowed it, the
//! URL was built by Tauri's own converter — and WebView2 still refused to load
//! audio from it.
//!
//! The durable fix is the one proven approach: **serve the bytes over real HTTP
//! on loopback**. That is what a browser media element is designed for, what
//! `Dj2Swagittarius/spotless` does (`/api/stream/[id]`), and what every desktop
//! media app that proxies a CDN ends up doing. There is no scheme translation,
//! no CSP origin form to get wrong per platform, and Range/If-Range work
//! because a real HTTP server implements them.
//!
//! ## Shape
//!
//! * Bound to `127.0.0.1` on an **ephemeral port** chosen by the OS, so two
//!   copies of the app cannot collide and nothing is exposed off-device.
//! * Every URL carries a token generated at startup. A page running in a
//!   normal browser cannot read another origin's audio, and a random local
//!   process cannot guess the port *and* the token.
//! * `GET /stream/<handle>` streams the upstream body with `Range` support.
//! * `GET /health` answers `ok` — used by the diagnostics readout.

use crate::byterange::{content_range_value, parse_range, RangeOutcome};
use serde::Serialize;
use crate::providers::http_client;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// What `resolve_stream_url` hands the frontend.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamHandle {
    /// A `http://127.0.0.1:<port>/stream/<id>?t=<token>` URL, or an asset URL
    /// for local files. Loaded directly by the media element.
    pub url: String,
    /// `full` | `preview` — what the UI labels the track with.
    pub kind: String,
}

/// One registered upstream stream.
#[derive(Clone)]
struct Entry {
    url: String,
    headers: Vec<(String, String)>,
}

/// Handles the frontend can ask for, keyed by an opaque id.
///
/// Also holds the server's address and token, so the command layer needs a
/// single managed state to build a playable URL.
struct Inner {
    map: HashMap<String, Entry>,
}

pub struct AudioServer {
    inner: Mutex<Inner>,
    next: AtomicU64,
    port: u16,
    token: String,
}

/// How many resolved handles to keep before evicting. A paused track holds its
/// handle for the length of the pause, so this is generous.
const MAX_HANDLES: usize = 128;

impl AudioServer {
    /// Bind the listener and spawn the accept loop.
    ///
    /// Returns the managed handle; `port` and `token` are needed to build URLs
    /// so they live inside it rather than in separate statics.
    pub async fn start() -> std::io::Result<Arc<Self>> {
        // Port 0 asks the OS for a free port. `127.0.0.1` keeps the socket off
        // the network entirely.
        let listener = TcpListener::bind(("127.0.0.1", 0u16)).await?;
        let port = listener.local_addr()?.port();
        let token = random_token();

        let server = Arc::new(AudioServer {
            inner: Mutex::new(Inner { map: HashMap::new() }),
            next: AtomicU64::new(0),
            port,
            token,
        });

        let accept_server = Arc::clone(&server);
        tauri::async_runtime::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((socket, _)) => {
                        let s = Arc::clone(&accept_server);
                        // One task per connection: a slow upstream must not
                        // block the accept loop or a second track.
                        tauri::async_runtime::spawn(async move {
                            let _ = s.serve(socket).await;
                        });
                    }
                    Err(e) => {
                        tracing::warn!("audio server accept failed: {e}");
                        // A transient accept error must not kill the server.
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                }
            }
        });

        tracing::info!("audio server listening on 127.0.0.1:{port}");
        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Register an upstream stream and return the URL the media element loads.
    pub fn register(&self, url: String, headers: Vec<(String, String)>) -> String {
        let id = format!("s{}", self.next.fetch_add(1, Ordering::Relaxed));
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.map.len() >= MAX_HANDLES {
                if let Some(oldest) = inner.map.keys().next().cloned() {
                    inner.map.remove(&oldest);
                }
            }
            inner.map.insert(id.clone(), Entry { url, headers });
        }
        // Plain http + loopback: no scheme rules, no per-platform origin form.
        format!("http://127.0.0.1:{}/stream/{}?t={}", self.port, id, self.token)
    }

    fn entry(&self, id: &str) -> Option<Entry> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.map.get(id).cloned()
    }

    // ── connection handling ──────────────────────────────────────────────

    async fn serve(&self, mut socket: TcpStream) -> std::io::Result<()> {
        // Only the request line and headers are needed; a media request never
        // has a body.
        let mut buf = vec![0u8; 8192];
        let mut filled = 0usize;
        loop {
            if filled == buf.len() {
                return self
                    .respond_text(&mut socket, 431, "Request Header Fields Too Large", "")
                    .await;
            }
            let n = socket.read(&mut buf[filled..]).await?;
            if n == 0 {
                return Ok(());
            }
            filled += n;
            if buf[..filled].windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }

        let head = String::from_utf8_lossy(&buf[..filled]).to_string();
        let mut lines = head.lines();
        let Some(request_line) = lines.next() else {
            return self.respond_text(&mut socket, 400, "Bad Request", "").await;
        };
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");

        // Only the token holder may read audio.
        let (path, query) = match target.split_once('?') {
            Some((p, q)) => (p, q),
            None => (target, ""),
        };
        let token_ok = query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .any(|(k, v)| k == "t" && v == self.token);
        if !token_ok {
            return self.respond_text(&mut socket, 403, "Forbidden", "").await;
        }

        if method == "OPTIONS" {
            // Not needed by a media element, but harmless and keeps the door
            // open for a fetch() caller.
            return self.respond_options(&mut socket).await;
        }
        if method != "GET" && method != "HEAD" {
            return self.respond_text(&mut socket, 405, "Method Not Allowed", "").await;
        }

        if path == "/health" {
            return self.respond_text(&mut socket, 200, "OK", "ok").await;
        }

        let Some(id) = path.strip_prefix("/stream/") else {
            return self.respond_text(&mut socket, 404, "Not Found", "").await;
        };

        let range_header = head
            .lines()
            .find_map(|l| l.strip_prefix("Range:").or_else(|| l.strip_prefix("range:")))
            .map(str::trim)
            .map(str::to_string);

        self.stream_upstream(&mut socket, id, range_header.as_deref(), method == "HEAD")
            .await
    }

    async fn respond_options(&self, socket: &mut TcpStream) -> std::io::Result<()> {
        let resp = "HTTP/1.1 204 No Content\r\n\
                    Access-Control-Allow-Origin: *\r\n\
                    Access-Control-Allow-Headers: Range\r\n\
                    Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
                    Access-Control-Max-Age: 86400\r\n\
                    Content-Length: 0\r\n\r\n";
        socket.write_all(resp.as_bytes()).await?;
        socket.flush().await
    }

    async fn respond_text(
        &self,
        socket: &mut TcpStream,
        code: u16,
        reason: &str,
        body: &str,
    ) -> std::io::Result<()> {
        let resp = format!(
            "HTTP/1.1 {code} {reason}\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(resp.as_bytes()).await?;
        socket.flush().await
    }

    /// Proxy the upstream body, honouring `Range`.
    async fn stream_upstream(
        &self,
        socket: &mut TcpStream,
        id: &str,
        range: Option<&str>,
        head_only: bool,
    ) -> std::io::Result<()> {
        let Some(entry) = self.entry(id) else {
            return self.respond_text(socket, 404, "Not Found", "unknown stream").await;
        };

        let mut req = http_client().get(&entry.url);
        for (k, v) in headers_for(&entry.url).into_iter().chain(entry.headers.clone()) {
            req = req.header(k, v);
        }
        if let Some(r) = range {
            req = req.header("Range", r);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("upstream fetch failed: {e}");
                return self.respond_text(socket, 502, "Bad Gateway", "upstream unavailable").await;
            }
        };

        let status = resp.status().as_u16();
        let content_type = media_type_for(
            &entry.url,
            resp.headers().get("content-type").and_then(|v| v.to_str().ok()),
        );
        let content_len = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let content_range = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        // Re-derive Content-Range ourselves when the upstream answered a range
        // but omitted the header, so the element can compute duration.
        let derived_range = match (range, content_len) {
            (Some(r), Some(len)) if status == 206 => match parse_range(Some(r), len) {
                RangeOutcome::Satisfiable(br) => Some(content_range_value(br, len)),
                _ => None,
            },
            _ => None,
        };

        let mut header_block = format!(
            "HTTP/1.1 {status} {}\r\n\
             Content-Type: {content_type}\r\n\
             Accept-Ranges: bytes\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\n\
             Cache-Control: no-store\r\n\
             Connection: close\r\n",
            status_reason(status)
        );
        if let Some(l) = content_len {
            header_block.push_str(&format!("Content-Length: {l}\r\n"));
        }
        if let Some(cr) = content_range.or(derived_range) {
            header_block.push_str(&format!("Content-Range: {cr}\r\n"));
        }
        header_block.push_str("\r\n");
        socket.write_all(header_block.as_bytes()).await?;

        if head_only {
            socket.flush().await?;
            return Ok(());
        }

        // Stream chunk by chunk: a 5-minute track is several megabytes and
        // buffering would delay first sound by the whole download.
        use futures_util::StreamExt;
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            match chunk {
                Ok(bytes) => {
                    if let Err(e) = socket.write_all(&bytes).await {
                        // Client seeked away or closed: expected, not an error
                        // worth surfacing.
                        tracing::debug!("client disconnected mid-stream: {e}");
                        return Ok(());
                    }
                }
                Err(e) => {
                    // The connection is already committed to a 200/206, so the
                    // only honest signal left is closing the socket early. The
                    // media element reports this as a network error.
                    tracing::warn!("upstream stream broke: {e}");
                    return Ok(());
                }
            }
        }
        socket.flush().await
    }
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        206 => "Partial Content",
        403 => "Forbidden",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        _ => "OK",
    }
}

/// 32 hex characters from a random-ish source. Not a cryptographic secret —
/// it only has to stop a local page or process from guessing the URL.
fn random_token() -> String {
    use std::hash::{Hash, Hasher};
    let mut out = String::with_capacity(32);
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    for i in 0..4u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (seed, i, std::process::id()).hash(&mut h);
        out.push_str(&format!("{:08x}", h.finish() as u32));
    }
    out
}

/// Headers a given upstream host needs. Some CDNs only serve their own player;
/// a plain desktop-browser UA is the safest common denominator.
fn headers_for(url: &str) -> Vec<(String, String)> {
    let mut out = vec![(
        "User-Agent".to_string(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
         (KHTML, like Gecko) Chrome/126.0 Safari/537.36"
            .to_string(),
    )];
    if url.contains("dzcdn.net") || url.contains("deezer.com") {
        out.push(("Referer".into(), "https://www.deezer.com/".into()));
    } else if url.contains("audius.co") || url.contains("audiuscontent.com") {
        out.push(("Accept".into(), "audio/mpeg,audio/*;q=0.9,*/*;q=0.8".into()));
    }
    out
}

/// What to tell the element the payload is. Some Audius nodes omit
/// `Content-Type`, so fall back to the extension.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_type_falls_back_to_the_extension() {
        assert_eq!(media_type_for("https://x/y.mp3", None), "audio/mpeg");
        assert_eq!(media_type_for("https://x/y.m4a?z=1", None), "audio/mp4");
        // An upstream type wins when it is a media type.
        assert_eq!(media_type_for("https://x/y.mp3", Some("audio/ogg")), "audio/ogg");
        // ...but not when it is an error page.
        assert_eq!(
            media_type_for("https://x/y.mp3", Some("text/html")),
            "audio/mpeg"
        );
    }

    #[test]
    fn tokens_are_32_hex_characters() {
        let t = random_token();
        assert_eq!(t.len(), 32);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn different_tokens_each_call() {
        assert_ne!(random_token(), random_token());
    }
}

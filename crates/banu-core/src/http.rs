//! A small, fast HTTP/1.1 server.
//!
//! Design notes for latency:
//! * one thread per connection, keep-alive with a 30 s idle timeout, so the
//!   TCP + TLS-less handshake cost is paid once per session, not per request;
//! * `TCP_NODELAY` set — no Nagle batching of small JSON replies;
//! * handler returns a fully rendered `Response`, so nothing is serialized
//!   under a lock;
//! * static files and audio support `Range:` requests, so the browser can seek
//!   without re-downloading a byte.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub peer: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn param(&self, name: &str) -> Option<String> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| crate::util::percent_decode(v))
    }

    pub fn body_str(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Option<crate::util::Json> {
        crate::util::parse_json(&self.body_str())
    }

    /// Bearer token from `Authorization` or an `?auth=` fallback (for
    /// `<audio>`/`<img>` tags which cannot set headers).
    pub fn token(&self) -> Option<String> {
        if let Some(h) = self.header("authorization") {
            let t = h.trim();
            if let Some(rest) = t.strip_prefix("Bearer ") {
                return Some(rest.trim().to_string());
            }
            if let Some(rest) = t.strip_prefix("bearer ") {
                return Some(rest.trim().to_string());
            }
            return Some(t.to_string());
        }
        self.param("auth")
    }
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub cache: &'static str,
    pub extra: Vec<(String, String)>,
}

impl Response {
    pub fn new(status: u16, ct: &str, body: Vec<u8>) -> Self {
        Response {
            status,
            content_type: ct.to_string(),
            body,
            cache: "no-store",
            extra: Vec::new(),
        }
    }

    pub fn json(body: String) -> Self {
        let mut r = Response::new(200, "application/json; charset=utf-8", body.into_bytes());
        r.cache = "no-store";
        r
    }

    pub fn json_status(status: u16, body: String) -> Self {
        let mut r = Response::new(status, "application/json; charset=utf-8", body.into_bytes());
        r.cache = "no-store";
        r
    }

    pub fn text(status: u16, body: &str) -> Self {
        Response::new(status, "text/plain; charset=utf-8", body.as_bytes().to_vec())
    }

    pub fn error(status: u16, message: &str) -> Self {
        Response::json_status(
            status,
            format!(r#"{{"error":"{}"}}"#, crate::util::json_escape(message)),
        )
    }

    pub fn redirect(to: &str) -> Self {
        let mut r = Response::new(302, "text/plain; charset=utf-8", Vec::new());
        r.extra.push(("Location".into(), to.to_string()));
        r
    }

    pub fn cacheable(mut self) -> Self {
        self.cache = "public, max-age=86400";
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        _ => "OK",
    }
}

fn write_headers(
    out: &mut Vec<u8>,
    status: u16,
    len: usize,
    content_type: &str,
    cache: &str,
    extra: &[(String, String)],
    keep_alive: bool,
) {
    out.extend_from_slice(
        format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nConnection: {}\r\nServer: banu-music\r\n",
            status,
            reason(status),
            content_type,
            len,
            cache,
            if keep_alive { "keep-alive" } else { "close" }
        )
        .as_bytes(),
    );
    for (k, v) in extra {
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    out.extend_from_slice(b"Access-Control-Allow-Origin: *\r\n");
    out.extend_from_slice(b"Access-Control-Allow-Headers: Content-Type, Authorization, Range\r\n");
    out.extend_from_slice(b"Access-Control-Allow-Methods: GET, POST, PUT, PATCH, DELETE, OPTIONS\r\n");
    out.extend_from_slice(b"Access-Control-Expose-Headers: Content-Range, Accept-Ranges, Content-Length\r\n");
    out.extend_from_slice(b"\r\n");
}

fn read_request(reader: &mut BufReader<TcpStream>, peer: &str) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let line = line.trim_end().to_string();
    if line.is_empty() {
        return Ok(None);
    }
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or("GET").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), parse_query(q)),
        None => (target, Vec::new()),
    };

    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        let h = h.trim_end().to_string();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }

    let len: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let len = len.min(8 * 1024 * 1024);
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body)?;
    }

    Ok(Some(Request {
        method,
        path: crate::util::percent_decode(&path),
        query,
        headers,
        body,
        peer: peer.to_string(),
    }))
}

fn parse_query(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (pair.to_string(), String::new()),
        })
        .collect()
}

pub type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

/// Blocking accept loop. Spawns one thread per connection.
pub fn serve(addr: &str, handler: Handler) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    serve_on(listener, handler)
}

/// Accept loop. Each connection gets a thread that serves it keep-alive.
///
/// A worker pool is deliberately avoided: for a music app the connection count
/// is small (one or two per client) and each thread blocks mostly on I/O, so
/// the OS scheduler does the right thing without a runtime.
pub fn serve_on(listener: TcpListener, handler: Handler) -> std::io::Result<()> {
    for stream in listener.incoming() {
        let h = handler.clone();
        match stream {
            Ok(s) => {
                std::thread::spawn(move || {
                    let _ = handle_conn(s, h);
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    Ok(())
}

fn handle_conn(stream: TcpStream, handler: Handler) -> std::io::Result<()> {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let peer = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| "-".into());
    let mut reader = BufReader::with_capacity(16 * 1024, stream.try_clone()?);
    let mut out_stream = stream;

    // Persistent connection: serve requests until the client goes away.
    loop {
        let req = match read_request(&mut reader, &peer) {
            Ok(Some(r)) => r,
            _ => break,
        };
        let keep_alive = req
            .header("connection")
            .map(|c| !c.eq_ignore_ascii_case("close"))
            .unwrap_or(true);

        if req.method == "OPTIONS" {
            let mut buf = Vec::new();
            write_headers(&mut buf, 204, 0, "text/plain", "no-store", &[], keep_alive);
            out_stream.write_all(&buf)?;
            if !keep_alive {
                break;
            }
            continue;
        }

        let resp = handler(&req);
        let is_head = req.method == "HEAD";

        // Range support for static/audio bodies.
        let range = req.header("range").and_then(|r| parse_range(r, resp.body.len()));
        let mut buf = Vec::with_capacity(resp.body.len() + 512);
        match range {
            Some((start, end)) => {
                let slice = &resp.body[start..=end];
                let mut extra = resp.extra.clone();
                extra.push((
                    "Content-Range".into(),
                    format!("bytes {}-{}/{}", start, end, resp.body.len()),
                ));
                extra.push(("Accept-Ranges".into(), "bytes".into()));
                write_headers(
                    &mut buf,
                    206,
                    slice.len(),
                    &resp.content_type,
                    resp.cache,
                    &extra,
                    keep_alive,
                );
                if !is_head {
                    buf.extend_from_slice(slice);
                }
            }
            None => {
                let mut extra = resp.extra.clone();
                if resp.content_type.starts_with("audio/") || resp.content_type.starts_with("video/") {
                    extra.push(("Accept-Ranges".into(), "bytes".into()));
                }
                write_headers(
                    &mut buf,
                    resp.status,
                    resp.body.len(),
                    &resp.content_type,
                    resp.cache,
                    &extra,
                    keep_alive,
                );
                if !is_head {
                    buf.extend_from_slice(&resp.body);
                }
            }
        }
        out_stream.write_all(&buf)?;
        let _ = out_stream.flush();

        if !keep_alive {
            break;
        }
    }
    Ok(())
}

/// `bytes=0-1023` / `bytes=1024-` / `bytes=-512`
pub fn parse_range(header: &str, len: usize) -> Option<(usize, usize)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = if a.trim().is_empty() {
        let n: usize = b.trim().parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let start: usize = a.trim().parse().ok()?;
        let end = if b.trim().is_empty() {
            len - 1
        } else {
            b.trim().parse::<usize>().ok()?.min(len - 1)
        };
        (start, end)
    };
    if start > end || start >= len {
        return None;
    }
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=2000-", 1000), None);
    }
}

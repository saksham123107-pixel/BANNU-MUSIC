//! Transport-neutral request/response types.
//!
//! The Windows app talks to the application layer in-process, so there is no
//! socket and no HTTP — but keeping the same `Request`/`Response` shapes means
//! the routing code is identical, and an optional network mode (phone ⇄ PC)
//! can reuse it unchanged.

use crate::util::Json;

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// Build a GET request with a query string of `(key, value)` pairs.
    pub fn get(path: &str, query: &[(&str, &str)]) -> Request {
        Request {
            method: "GET".to_string(),
            path: path.to_string(),
            query: query
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Build a POST request with a JSON body.
    pub fn post(path: &str, body: &str) -> Request {
        Request {
            method: "POST".to_string(),
            path: path.to_string(),
            query: Vec::new(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    /// `Authorization: Bearer <token>` (or `?auth=`), which is how the app
    /// layer identifies a user without a transport.
    pub fn token(&self) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .and_then(|(_, v)| v.trim().strip_prefix("Bearer ").map(|t| t.trim().to_string()))
            .or_else(|| self.param("auth"))
    }

    pub fn param(&self, name: &str) -> Option<String> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| crate::util::percent_decode(v))
    }

    pub fn json(&self) -> Option<Json> {
        crate::util::parse_json(&String::from_utf8_lossy(&self.body))
    }

    pub fn body_str(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(body: String) -> Response {
        Response {
            status: 200,
            content_type: "application/json".into(),
            body: body.into_bytes(),
        }
    }

    pub fn json_status(status: u16, body: String) -> Response {
        Response {
            status,
            content_type: "application/json".into(),
            body: body.into_bytes(),
        }
    }

    pub fn error(status: u16, message: &str) -> Response {
        Response::json_status(
            status,
            format!(r#"{{"error":"{}"}}"#, crate::util::json_escape(message)),
        )
    }

    /// Decode the body as JSON text, for in-process callers.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

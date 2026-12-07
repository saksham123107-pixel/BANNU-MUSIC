//! The BANU MUSIC application layer: request routing and the JSON API.
//!
//! Separate from the `banu-server` binary so the desktop shell (and any future
//! embedder) can host the exact same API in-process.

pub mod api;

pub use api::{content_type, genre_demo, parse_catalog, App};

pub use banu_core;

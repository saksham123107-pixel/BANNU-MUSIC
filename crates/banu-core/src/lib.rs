//! # BANU MUSIC core
//!
//! A deliberately **dependency-free** music engine. Everything here is plain
//! `std`, so the binary builds offline, cold-starts in a few milliseconds and
//! serves requests with pre-rendered JSON.
//!
//! Modules:
//! * [`catalog`] — tracks / artists / albums + the latency-critical search index
//! * [`library`] — users, likes, playlists, play counts (in-memory + JSON persistence)
//! * [`queue`]   — the shared audio queue (atomic pops, multi-device)
//! * [`http`]    — a small, fast HTTP/1.1 server (keep-alive, Range requests)
//! * [`sha256`]  — password hashing (FIPS 180-4) with no dependencies
//! * [`json`]    — JSON building helpers for pre-rendered responses
//! * [`util`]    — ids, time, escaping, a minimal JSON parser
//! * [`model`]   — shared data types

pub mod catalog;
pub mod http;
pub mod json;
pub mod library;
pub mod model;
pub mod queue;
pub mod sha256;
pub mod util;

pub use catalog::Catalog;
pub use library::Library;
pub use model::*;
pub use queue::Queue;

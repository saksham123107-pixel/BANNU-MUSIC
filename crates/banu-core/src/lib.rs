//! # BANU MUSIC core
//!
//! A deliberately **dependency-free** music engine. Everything here is plain
//! `std`, so both apps build offline and cold-start in a few milliseconds: the
//! catalog is parsed once and every screen is rendered from memory.
//!
//! Modules:
//! * [`catalog`] — tracks / artists / albums + the latency-critical search index
//! * [`library`] — users, likes, playlists, play counts (in-memory + JSON persistence)
//! * [`queue`]   — the shared audio queue (atomic pops, multi-device)
//! * [`sha256`]  — hashing (FIPS 180-4) with no dependencies
//! * [`json`]    — JSON building helpers for pre-rendered responses
//! * [`util`]    — ids, time, escaping, a minimal JSON parser
//! * [`proto`]   — transport-neutral `Request`/`Response` used by the app layer
//! * [`model`]   — shared data types

pub mod catalog;
pub mod json;
pub mod library;
pub mod model;
pub mod proto;
pub mod queue;
pub mod sha256;
pub mod util;

pub use catalog::Catalog;
pub use library::Library;
pub use model::*;
pub use queue::Queue;

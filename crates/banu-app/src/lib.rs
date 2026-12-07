//! The BANU MUSIC application layer.
//!
//! In-process JSON API over the catalog and library: routing, browse, search,
//! accounts, likes, playlists and the shared queue. Both apps use the same
//! functions, so search ranking and library behaviour can never drift.

pub mod api;

pub use api::{genre_demo, parse_catalog, App};

pub use banu_core;

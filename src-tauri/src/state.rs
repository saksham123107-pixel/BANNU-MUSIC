//! Shared application state.
//!
//! One `AppState` lives for the whole process. The aggregator sits behind an
//! `Arc` inside a `std::sync::RwLock`, so callers take a cheap snapshot and drop
//! the guard immediately — that keeps every async command's future `Send` and
//! lets a provider rebuild happen without waiting on in-flight searches.

use crate::aggregator::Aggregator;
use crate::db::Db;
use crate::providers::{
    archive::InternetArchive, audius::Audius, local::Local,
    openverse::Openverse, radio::RadioBrowser, ytdlp::WebAudio, MusicProvider,
};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

pub struct AppState {
    pub db: Arc<Db>,
    aggregator: RwLock<Arc<Aggregator>>,
    /// Where generated artwork (extracted from local files) lives.
    pub cache_dir: PathBuf,
    /// Application data directory (database location).
    pub data_dir: PathBuf,
}

impl AppState {
    /// Cheap, `Send` handle to the current aggregator. The lock is released
    /// before any `.await`.
    pub fn agg(&self) -> Arc<Aggregator> {
        self.aggregator
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// (Re)build the provider list from current settings.
    pub fn rebuild_providers(&self) {
        let audius_key = self.db.setting("audius_api_key");
        // Only providers that can serve a *whole* song are wired in. Deezer and
        // iTunes were removed on request: both serve 30-second label previews,
        // and a row of tracks that stop after 30 seconds reads as a broken app
        // rather than as a licensing boundary. Their source files are kept (and
        // still compile) so re-enabling one is a single line, not a rewrite.
        let providers: Vec<Arc<dyn MusicProvider>> = vec![
            Arc::new(Audius::new(audius_key)),
            Arc::new(InternetArchive),
            Arc::new(Openverse),
            Arc::new(RadioBrowser),
            // Full-length fallback. Off the generic fan-out, so it costs
            // nothing until a track genuinely has no other source.
            Arc::new(WebAudio::new()),
            Arc::new(Local),
        ];
        let mut guard = self.aggregator.write().unwrap_or_else(|e| e.into_inner());
        *guard = Arc::new(Aggregator::new(providers));
    }

    pub fn new(db: Arc<Db>, cache_dir: PathBuf, data_dir: PathBuf) -> Self {
        AppState {
            db,
            aggregator: RwLock::new(Arc::new(Aggregator::new(Vec::new()))),
            cache_dir,
            data_dir,
        }
    }
}

//! JustMusic — Rust core entry point.
//!
//! Responsibilities that live here rather than in the webview:
//!   * selecting the data/cache directories and opening SQLite;
//!   * constructing the provider set and the aggregator;
//!   * registering the IPC commands.
//!
//! System media integration (hardware media keys, the Windows "now playing"
//! flyout, Android lock-screen controls) is provided by the WebView's platform
//! media session, which `src/core/player.ts` drives through the Media Session
//! API. That is the same integration other web-technology desktop players use,
//! and it behaves identically on Windows and Android without any FFI.

pub mod aggregator;
pub mod audio_server;
pub mod byterange;
pub mod cache;
pub mod commands;
pub mod db;
pub mod models;
pub mod providers;
pub mod state;
pub mod ytdlp;

use state::AppState;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "bannu_music_lib=info,tauri=warn".into()),
        )
        .init();

    tauri::Builder::default()
        // Provider audio is fetched in Rust and re-served over real HTTP on
        // loopback (see audio_server.rs). A custom protocol was tried first and
        // WebView2 refused to load media from it.
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let cache_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|_| data_dir.join("cache"));
            let _ = std::fs::create_dir_all(&data_dir);
            let _ = std::fs::create_dir_all(&cache_dir);

            let db = Arc::new(
                db::Db::open(&data_dir.join("bannu-music.db"))
                    .map_err(|e| format!("could not open the library database: {e}"))?,
            );

            // Re-grant asset protocol access to folders added in previous runs,
            // so local playback works immediately after a restart.
            for folder in db.folders() {
                let _ = app.asset_protocol_scope().allow_directory(&folder, true);
            }

            let state = AppState::new(db, cache_dir.clone(), data_dir);
            // Hand the state to Tauri first, then build providers from settings
            // via the managed handle (avoids using a moved value).
            app.manage(state);

            // Bind the loopback audio server before the window loads any audio.
            // Blocking here is deliberate: the port must be known before the
            // first resolve, and binding takes microseconds.
            let server = tauri::async_runtime::block_on(audio_server::AudioServer::start())
                .map_err(|e| format!("could not start the audio server: {e}"))?;
            app.manage(server);
            app.state::<AppState>().rebuild_providers();

            tracing::info!("JustMusic core ready (cache: {})", cache_dir.display());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::trending,
            commands::by_genre,
            commands::artist_tracks,
            commands::album_tracks,
            commands::home,
            commands::explore,
            commands::resolve_track,
            commands::resolve_stream_url,
            commands::liked_tracks,
            commands::set_like,
            commands::recently_played,
            commands::record_play,
            commands::playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::playlist_tracks,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::scan_folder,
            commands::local_folders,
            commands::remove_local_folder,
            commands::local_tracks,
            commands::local_artwork,
            commands::supported_audio_extensions,
            commands::providers,
            commands::provider_health,
            commands::get_setting,
            commands::set_setting,
            commands::app_info,
            commands::clear_history,
            commands::download_track,
            commands::downloads,
            commands::remove_download,
            commands::clear_downloads,
            commands::cached_track_url,
            commands::lyrics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JustMusic");
}

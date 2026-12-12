//! The Tauri IPC surface — the only door between the webview and the engine.
//!
//! Every command returns `Result<T, String>`: the frontend shows `error.message`
//! verbatim, so failures stay honest instead of becoming empty lists.

use crate::models::{Album, AudioKind, Playlist, ProviderStatus, SearchResults, Shelf, Track};
use crate::providers::local::{Local, AUDIO_EXTS};
use crate::state::AppState;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Manager, State};

/// Wall-clock ceiling for Home's network fan-out. Local shelves are assembled
/// before this and are never at risk. Six seconds is enough for a healthy
/// fan-out and short enough that a dead provider does not feel like a hang.
const HOME_NETWORK_BUDGET: std::time::Duration = std::time::Duration::from_millis(6_000);

// ────────────────────────────── search / browse ──────────────────────────

#[tauri::command]
pub async fn search(state: State<'_, AppState>, query: String, limit: Option<usize>) -> Result<SearchResults, String> {
    let q = query.trim().to_string();
    if q.is_empty() {
        return Ok(SearchResults {
            query: q,
            tracks: Vec::new(),
            artists: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            providers_ok: Vec::new(),
            providers_failed: Vec::new(),
            took_ms: 0,
            tracks_only: None,
        });
    }
    // The aggregator holds no lock across await points.
    let mut results = state.agg().search(&q, limit.unwrap_or(50)).await;

    // Local files answer in SQLite, not over the network, so they are merged
    // here: your own library should appear in a global search too. They are
    // full-playback and offline, so they lead the list.
    let local = state.db.search_local(&q, 20);
    if !local.is_empty() {
        let mut merged = local;
        let seen: std::collections::HashSet<String> = merged.iter().map(|t| t.id.clone()).collect();
        merged.extend(results.tracks.into_iter().filter(|t| !seen.contains(&t.id)));
        results.tracks = merged;
        if !results.providers_ok.iter().any(|p| p == "local") {
            results.providers_ok.push("local".into());
        }
    }

    // Deliberate providers: excluded from the generic fan-out because producing
    // track results costs a request per item (see
    // `MusicProvider::in_search_fanout`). One query each is still worth making —
    // openly licensed music is often the only place a *full-length* version of
    // an old or rare song exists, which is exactly what the 30-second preview
    // providers cannot offer. Both are time-boxed in parallel: a timeout is a
    // miss, never an error, and a slow Archive must not make search feel broken.
    let extra: Vec<Track> = {
        let agg = state.agg();
        let q = q.clone();
        let cap = limit.unwrap_or(50).min(50);
        async move {
            // Resolve both provider handles up front so the two searches are
            // genuinely concurrent, and clone the query for each.
            let openverse = agg.providers().iter().find(|p| p.id() == "openverse").cloned();
            let archive = agg.providers().iter().find(|p| p.id() == "archive").cloned();
            let q_ov = q.clone();
            let q_ar = q;
            let ov_fut = async move {
                match openverse {
                    Some(p) => p.search_tracks(&q_ov, 16.min(cap)).await.unwrap_or_default(),
                    None => Vec::new(),
                }
            };
            let ar_fut = async move {
                match archive {
                    Some(p) => p.search_tracks(&q_ar, 8.min(cap)).await.unwrap_or_default(),
                    None => Vec::new(),
                }
            };
            // Time-boxed: a slow source is a miss, never an error page.
            match tokio::time::timeout(
                std::time::Duration::from_millis(2_800),
                futures_util::future::join(ov_fut, ar_fut),
            )
            .await
            {
                Ok((ov, ar)) => ov.into_iter().chain(ar).collect(),
                Err(_) => Vec::new(),
            }
        }
    }
    .await;

    if !extra.is_empty() {
        // The 30-second fix, done without disturbing the ranking the user
        // expects: the results list keeps its order. Where a *full-length*
        // copy of a song already in the list exists, that row is upgraded in
        // place, so pressing play gives the whole track instead of 0:30.
        // Everything else is appended below, never promoted above a mainstream
        // match.
        let mut full_by_key: std::collections::HashMap<String, Track> = std::collections::HashMap::new();
        for track in &extra {
            full_by_key
                .entry(track.match_key())
                .or_insert_with(|| track.clone());
        }
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
        for slot in results.tracks.iter_mut() {
            if slot.audio == AudioKind::Full {
                continue;
            }
            let key = slot.match_key();
            if let Some(better) = full_by_key.get(&key) {
                used.insert(key);
                // Keep the position; adopt the playable source.
                *slot = better.clone();
            }
        }
        let seen: std::collections::HashSet<String> = results
            .tracks
            .iter()
            .map(|t| t.match_key())
            .collect();
        for track in extra {
            let key = track.match_key();
            if used.contains(&key) || seen.contains(&key) {
                continue;
            }
            results.tracks.push(track);
        }
        results.tracks.truncate(limit.unwrap_or(50) + 24);
        for id in ["openverse", "archive"] {
            if !results.providers_ok.iter().any(|p| p == id) {
                results.providers_ok.push(id.to_string());
            }
        }
    }
    Ok(results)
}

#[tauri::command]
pub async fn trending(state: State<'_, AppState>, limit: Option<usize>) -> Result<Vec<Track>, String> {
    Ok(state.agg().trending(limit.unwrap_or(40)).await)
}

#[tauri::command]
pub async fn by_genre(state: State<'_, AppState>, genre: String, limit: Option<usize>) -> Result<Vec<Track>, String> {
    Ok(state.agg().by_genre(&genre, limit.unwrap_or(30)).await)
}

#[tauri::command]
pub async fn artist_tracks(state: State<'_, AppState>, artist_id: String) -> Result<Vec<Track>, String> {
    Ok(state.agg().artist_tracks(&artist_id).await)
}

#[tauri::command]
pub async fn album_tracks(state: State<'_, AppState>, album_id: String) -> Result<(Album, Vec<Track>), String> {
    let agg = state.agg();
    agg.album_tracks(&album_id)
        .await
        .ok_or_else(|| format!("Album {album_id} could not be loaded"))
}

/// Trending tracks from a named provider, fetched directly from the aggregator's
/// provider list. Used for sources that opted out of the generic fan-out and
/// therefore never appear in a blended search — they get their own labelled
/// shelf instead. Time-boxed so a slow provider cannot delay Home.
async fn provider_trending(
    agg: &crate::aggregator::Aggregator,
    id: &str,
    limit: usize,
    budget_ms: u64,
) -> Vec<Track> {
    let provider = agg.providers().iter().find(|p| p.id() == id).cloned();
    let Some(p) = provider else { return Vec::new() };
    match tokio::time::timeout(
        std::time::Duration::from_millis(budget_ms),
        p.trending(limit),
    )
    .await
    {
        Ok(Ok(list)) => list,
        // A slow or failing source is an empty shelf, never an error page.
        _ => Vec::new(),
    }
}

/// Home screen: one call, several shelves, all from real provider data plus the
/// user's own history. Sections that would be empty are omitted, never faked.
#[tauri::command]
pub async fn home(state: State<'_, AppState>) -> Result<Vec<Shelf>, String> {
    let mut shelves = Vec::new();

    let recent = state.db.recently_played(20);
    if !recent.is_empty() {
        shelves.push(Shelf {
            title: "Jump back in".into(),
            subtitle: Some("Recently played".into()),
            tracks: recent,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }

    let liked = state.db.likes(20);
    if !liked.is_empty() {
        shelves.push(Shelf {
            title: "Liked songs".into(),
            subtitle: Some(format!("{} tracks", liked.len())),
            tracks: liked,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }

    let local = state.db.local_tracks(20);
    if !local.is_empty() {
        shelves.push(Shelf {
            title: "On this device".into(),
            subtitle: Some(format!("{} files", state.db.local_count())),
            tracks: local,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }

    // Everything below is a network fan-out. Running these one after another
    // meant Home blocked on up to 11 sequential aggregator calls — each of which
    // itself queries four providers — so a slow provider could hold the page for
    // minutes. They are independent, so run them together and join once.
    let agg = state.agg();
    let artists = state.db.top_artists(3);
    let genres: [&str; 7] = ["Bollywood", "Punjabi", "Tamil", "Telugu", "Bengali", "Lo-Fi", "EDM"];

    let trending_fut = {
        let agg = agg.clone();
        async move { agg.trending(20).await }
    };
    // Openly licensed and live sources are queried directly rather than through
    // the aggregator's mixed search: they are a different *kind* of audio
    // (full-length, free) and deserve labelled shelves instead of being blended
    // invisibly into the mainstream rows. All three run concurrently.
    let free_fut = {
        let agg = agg.clone();
        async move {
            let (archive, openverse) = futures_util::future::join(
                provider_trending(&agg, "archive", 12, 3_000),
                provider_trending(&agg, "openverse", 12, 3_000),
            )
            .await;
            (archive, openverse)
        }
    };
    let radio_fut = {
        let agg = agg.clone();
        async move { provider_trending(&agg, "radio", 12, 3_000).await }
    };
    let artist_futs = artists.iter().map(|artist| {
        let agg = agg.clone();
        let artist = artist.clone();
        async move {
            // Tracks only: an artist shelf needs no album/artist metadata, and
            // the full search costs three requests per provider per shelf.
            (artist.clone(), agg.search_tracks_only(&artist, 12).await)
        }
    });
    let genre_futs = genres.iter().map(|genre| {
        let agg = agg.clone();
        let genre = *genre;
        async move { (genre, agg.by_genre_tracks_only(genre, 12).await) }
    });

    // Hard ceiling on the whole network half of Home. The local shelves (recent,
    // liked, local files) are already assembled above and are unaffected: if the
    // network is slow the page still paints with what it owns, and the missing
    // rows simply do not appear. This is what keeps "slow network" from looking
    // like "the app is broken".
    let network = async move {
        futures_util::future::join5(
            trending_fut,
            free_fut,
            radio_fut,
            futures_util::future::join_all(artist_futs),
            futures_util::future::join_all(genre_futs),
        )
        .await
    };
    let joined = tokio::time::timeout(HOME_NETWORK_BUDGET, network).await;
    let (trending, (archive, openverse), radio, artist_rows, genre_rows) = match joined {
        Ok(v) => v,
        // Budget exhausted: no network shelves this time.
        Err(_) => (Vec::new(), (Vec::new(), Vec::new()), Vec::new(), Vec::new(), Vec::new()),
    };

    if !trending.is_empty() {
        shelves.push(Shelf {
            title: "Trending now".into(),
            subtitle: Some("From Audius".into()),
            tracks: trending,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }

    // Openly licensed audio, labelled for what it is. These tracks are
    // full-length and free to play — a different promise from the preview rows.
    if archive.len() >= 4 {
        shelves.push(Shelf {
            title: "Free & openly licensed".into(),
            subtitle: Some("Internet Archive · full-length, Creative Commons".into()),
            tracks: archive,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    if openverse.len() >= 4 {
        shelves.push(Shelf {
            title: "Independent & CC-licensed".into(),
            subtitle: Some("Openverse · complete songs, artist-credited".into()),
            tracks: openverse,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    // Live radio: no seek, no duration, but never a 30-second cut-off.
    if radio.len() >= 4 {
        shelves.push(Shelf {
            title: "Live radio".into(),
            subtitle: Some("Radio Browser · always-on streams".into()),
            tracks: radio,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }

    // "Made for you" is derived from what the user actually played; with no
    // history it is simply absent rather than fabricated.
    for (artist, tracks) in artist_rows {
        if !tracks.is_empty() {
            shelves.push(Shelf {
                title: format!("More from {artist}"),
                subtitle: Some("Because you listened".into()),
                tracks,
                albums: Vec::new(),
                artists: Vec::new(),
            });
        }
    }

    // Genre rows: Indian languages first, since that is the stated focus.
    for (genre, tracks) in genre_rows {
        if tracks.len() >= 4 {
            shelves.push(Shelf {
                title: genre.to_string(),
                subtitle: Some("Popular right now".into()),
                tracks,
                albums: Vec::new(),
                artists: Vec::new(),
            });
        }
    }

    Ok(shelves)
}

/// Explore screen: charts and editorial playlists from every provider.
#[tauri::command]
pub async fn explore(state: State<'_, AppState>) -> Result<Vec<Shelf>, String> {
    // Six independent searches. Sequentially this was six full provider
    // fan-outs in series — the reason Explore could hang on "Loading…" — so they
    // run concurrently and are then assembled in a fixed display order.
    const QUERIES: [(&str, &str, usize); 6] = [
        ("Charts", "top hits 2026", 20),
        ("New releases 2026", "new releases 2026", 12),
        ("Hindi hits", "hindi hits", 12),
        ("Punjabi hits", "punjabi hits", 12),
        ("Tamil hits", "tamil hits", 12),
        ("Instrumental", "instrumental", 12),
    ];

    let agg = state.agg();
    let futures = QUERIES.iter().map(|(title, query, limit)| {
        let agg = agg.clone();
        let title = *title;
        // Tracks only: these rows render tracks, so asking every provider for
        // albums and artists too tripled the request count for data the page
        // throws away. See `Aggregator::search_tracks_only`.
        async move { (title, agg.search_tracks_only(query, *limit).await) }
    });
    // Sources excluded from the generic fan-out get their own discovery rows:
    // openly licensed music and live radio are genuinely different browsing
    // propositions (full albums, netlabels, 78 rpm transfers, always-on
    // stations) and are worth a labelled shelf rather than a silent blend.
    let extra_rows = {
        let agg = agg.clone();
        async move {
            futures_util::future::join3(
                provider_trending(&agg, "archive", 14, 3_500),
                provider_trending(&agg, "openverse", 14, 3_500),
                provider_trending(&agg, "radio", 14, 3_500),
            )
            .await
        }
    };
    let (results, (archive, openverse, radio)) = futures_util::future::join(
        futures_util::future::join_all(futures),
        extra_rows,
    )
    .await;

    let mut shelves = Vec::new();
    if archive.len() >= 4 {
        shelves.push(Shelf {
            title: "Openly licensed".into(),
            subtitle: Some("Internet Archive · free to play in full".into()),
            tracks: archive,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    if openverse.len() >= 4 {
        shelves.push(Shelf {
            title: "Independent & CC-licensed".into(),
            subtitle: Some("Openverse · complete songs, artist-credited".into()),
            tracks: openverse,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    if radio.len() >= 4 {
        shelves.push(Shelf {
            title: "Live radio".into(),
            subtitle: Some("Radio Browser · always-on streams".into()),
            tracks: radio,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    for (title, tracks) in results {
        if tracks.is_empty() {
            continue;
        }
        shelves.push(Shelf {
            title: title.to_string(),
            subtitle: Some(
                if title == "Charts" {
                    "What people are playing".to_string()
                } else {
                    "From the catalogues".to_string()
                },
            ),
            tracks,
            albums: Vec::new(),
            artists: Vec::new(),
        });
    }
    Ok(shelves)
}

#[derive(Serialize)]
pub struct ResolvedTrack {
    pub url: String,
    pub kind: String,
    pub title: String,
    pub artist: String,
}

/// Turn a track into a URL the `<audio>` element can play.
///
/// Local files are exposed through the asset protocol (scoped to the folders
/// the user actually added); remote previews and Audius streams are plain HTTPS
/// URLs. A track that cannot play returns an error, never a silent no-op.
#[tauri::command]
pub async fn resolve_track(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    track: Track,
) -> Result<ResolvedTrack, String> {
    if track.provider == "local" {
        let path = track
            .local_path
            .clone()
            .ok_or_else(|| "Local track has no file path".to_string())?;
        // Allow the folder that contains this file for the asset protocol.
        if let Some(parent) = PathBuf::from(&path).parent() {
            let _ = window.asset_protocol_scope().allow_directory(parent, true);
        }
        return Ok(ResolvedTrack {
            url: asset_url(&path),
            kind: "full".into(),
            title: track.title,
            artist: track.artist,
        });
    }
    let resolved = state.agg().resolve(&track).await?;
    Ok(ResolvedTrack {
        url: resolved.url,
        kind: resolved.kind.as_str().to_string(),
        title: track.title,
        artist: track.artist,
    })
}

/// Resolve a track to a URL the `<audio>` element can actually load.
///
/// Remote tracks are routed through the Rust streaming proxy (`stream_proxy`)
/// and come back as a same-origin URL. Pointing the element straight at a
/// provider CDN is what broke playback for every song: the Audius stream
/// endpoint redirects cross-origin to a node that sends no CORS headers, and
/// the preview CDNs reject a webview request whose UA/Referer is not theirs.
/// The proxy follows the redirect, sets the headers, and streams the bytes back
/// from an origin the webview already trusts.
///
/// Local files keep using the asset protocol — no proxy, no re-encode.
#[tauri::command]
pub async fn resolve_stream_url(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    registry: State<'_, crate::stream_proxy::StreamRegistry>,
    track: Track,
) -> Result<crate::stream_proxy::StreamHandle, String> {
    if track.provider == "local" {
        let path = track
            .local_path
            .clone()
            .ok_or_else(|| "Local track has no file path".to_string())?;
        if let Some(parent) = PathBuf::from(&path).parent() {
            let _ = window.asset_protocol_scope().allow_directory(parent, true);
        }
        return Ok(crate::stream_proxy::StreamHandle {
            url: asset_url(&path),
            kind: "full".into(),
        });
    }

    if track.audio == AudioKind::Unavailable {
        return Err(track
            .reason
            .clone()
            .unwrap_or_else(|| "This track cannot be played from any connected provider".into()));
    }

    let resolved = state.agg().resolve(&track).await?;
    if !crate::stream_proxy::should_proxy(&resolved.url) {
        // Anything that is not an http(s) URL (an asset URL, say) is handed
        // back untouched; the element already knows how to load it.
        return Ok(crate::stream_proxy::StreamHandle {
            url: resolved.url,
            kind: resolved.kind.as_str().to_string(),
        });
    }

    let id = registry.insert(resolved.url, Vec::new());
    // Build the URL *here*, with Tauri's own converter. The frontend used to
    // call `convertFileSrc` for this and pass `stream/<id>` as if it were a
    // file path, which relies on that helper treating a relative path exactly
    // like an absolute one. It does not everywhere: on Windows this produced a
    // URL the webview handed to the media element and got
    // MEDIA_ERR_SRC_NOT_SUPPORTED back, which is the "could not stream" toast.
    // `convert_file_src` is Tauri's documented Rust equivalent and applies the
    // platform rule itself (http://justmusic.localhost on Windows/Android,
    // justmusic://localhost elsewhere).
    let url = window
        .convert_file_src(format!("stream/{id}"), Some(crate::stream_proxy::PROTOCOL))
        .map_err(|e| format!("could not build the stream URL: {e}"))?
        .to_string();
    Ok(crate::stream_proxy::StreamHandle {
        url,
        kind: resolved.kind.as_str().to_string(),
    })
}

/// Mark a local file for the webview. The frontend converts this with Tauri's
/// `convertFileSrc`, which picks the platform-correct asset origin
/// (`http://asset.localhost` on Windows and Android, `asset://localhost`
/// elsewhere). Building that URL here would break one of the two targets.
fn asset_url(path: &str) -> String {
    format!("file://{path}")
}

// ────────────────────────────── library ──────────────────────────────────

#[tauri::command]
pub fn liked_tracks(state: State<'_, AppState>) -> Vec<Track> {
    state.db.likes(500)
}

#[tauri::command]
pub fn set_like(state: State<'_, AppState>, track: Track, liked: bool) -> Result<bool, String> {
    state.db.set_like(&track, liked).map_err(|e| e.to_string())?;
    Ok(liked)
}

#[tauri::command]
pub fn recently_played(state: State<'_, AppState>) -> Vec<Track> {
    state.db.recently_played(60)
}

#[tauri::command]
pub fn record_play(state: State<'_, AppState>, track: Track, ms_played: i64) -> Result<(), String> {
    state.db.record_play(&track, ms_played).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn playlists(state: State<'_, AppState>) -> Vec<Playlist> {
    state.db.playlists()
}

#[tauri::command]
pub fn create_playlist(state: State<'_, AppState>, name: String) -> Result<Playlist, String> {
    if name.trim().is_empty() {
        return Err("Playlist name cannot be empty".into());
    }
    state.db.create_playlist(name.trim(), None).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rename_playlist(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    state.db.rename_playlist(&id, name.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_playlist(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_playlist(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn playlist_tracks(state: State<'_, AppState>, id: String) -> Vec<Track> {
    state.db.playlist_tracks(&id)
}

#[tauri::command]
pub fn add_to_playlist(state: State<'_, AppState>, playlist_id: String, track: Track) -> Result<(), String> {
    state
        .db
        .add_to_playlist(&playlist_id, &track)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> Result<(), String> {
    state
        .db
        .remove_from_playlist(&playlist_id, &track_id)
        .map_err(|e| e.to_string())
}

// ────────────────────────────── local music ──────────────────────────────

#[derive(Serialize)]
pub struct ScanReport {
    pub files_found: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub folders: Vec<String>,
    pub took_ms: u64,
}

#[tauri::command]
pub async fn scan_folder(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    path: String,
) -> Result<ScanReport, String> {
    let dir = PathBuf::from(&path);
    if !dir.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    state.db.add_folder(&path).map_err(|e| e.to_string())?;
    // Local playback reads files directly: grant the asset scope now.
    let _ = window.asset_protocol_scope().allow_directory(&dir, true);

    let started = std::time::Instant::now();
    let folders: Vec<PathBuf> = state
        .db
        .folders()
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();

    // Filesystem + tag reading is blocking and can take seconds on a big
    // collection, so it runs off the async runtime.
    let tracks = tauri::async_runtime::spawn_blocking(move || Local::scan(&folders))
        .await
        .map_err(|e| e.to_string())?;

    let mut added = 0usize;
    let mut updated = 0usize;
    for track in &tracks {
        match state.db.upsert_local(track) {
            Ok(true) => added += 1,
            Ok(false) => updated += 1,
            Err(_) => {}
        }
    }
    let removed = state.db.prune_missing_local();
    state
        .db
        .set_setting("last_scan", &crate::db::db_now())
        .ok();

    Ok(ScanReport {
        files_found: tracks.len(),
        added,
        updated,
        removed,
        folders: state.db.folders(),
        took_ms: started.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
pub fn local_folders(state: State<'_, AppState>) -> Vec<String> {
    state.db.folders()
}

#[tauri::command]
pub fn remove_local_folder(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state.db.remove_folder(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn local_tracks(state: State<'_, AppState>, query: Option<String>, limit: Option<usize>) -> Vec<Track> {
    let limit = limit.unwrap_or(500);
    match query {
        Some(q) if !q.trim().is_empty() => state.db.search_local(&q, limit),
        _ => state.db.local_tracks(limit),
    }
}

/// Embedded cover art for a local track, cached as a file the webview can load.
#[tauri::command]
pub fn local_artwork(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    track_id: String,
) -> Result<Option<String>, String> {
    let tracks = state.db.local_tracks(100_000);
    let Some(track) = tracks.iter().find(|t| t.id == track_id || t.id == format!("local:{track_id}")) else {
        return Ok(None);
    };
    let Some(path) = track.local_path.clone() else { return Ok(None) };
    let cache = state.cache_dir.join("artwork");
    let _ = window.asset_protocol_scope().allow_directory(&cache, false);
    match Local::artwork_for(std::path::Path::new(&path), &cache) {
        Some(file) => Ok(Some(asset_url(&file.to_string_lossy()))),
        None => Ok(None),
    }
}

#[tauri::command]
pub fn supported_audio_extensions() -> Vec<String> {
    AUDIO_EXTS.iter().map(|s| s.to_string()).collect()
}

// ────────────────────────────── providers / settings ─────────────────────

#[tauri::command]
pub fn providers(state: State<'_, AppState>) -> Vec<ProviderStatus> {
    state.agg().statuses()
}

#[tauri::command]
pub async fn provider_health(state: State<'_, AppState>) -> Result<Vec<ProviderStatus>, String> {
    Ok(state.agg().statuses_with_health().await)
}

#[tauri::command]
pub fn get_setting(state: State<'_, AppState>, key: String) -> Option<String> {
    state.db.setting(&key)
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> {
    state.db.set_setting(&key, &value).map_err(|e| e.to_string())?;
    if key == "audius_api_key" {
        state.rebuild_providers();
    }
    Ok(())
}

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub db_path: String,
    pub cache_dir: String,
    pub local_files: i64,
    pub likes: usize,
    pub playlists: usize,
    pub platform: String,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db_path: state.db.path.to_string_lossy().to_string(),
        cache_dir: state.cache_dir.to_string_lossy().to_string(),
        local_files: state.db.local_count(),
        likes: state.db.likes(100_000).len(),
        playlists: state.db.playlists().len(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_history().map_err(|e| e.to_string())
}

// ────────────────────────────── downloads / cache ─────────────────────────

#[derive(Serialize)]
pub struct CacheEntry {
    pub track_id: String,
    pub file: String,
    pub bytes: u64,
    pub cached_at: i64,
    pub track: Option<Track>,
}

#[derive(Serialize)]
pub struct CacheSummary {
    pub entries: Vec<CacheEntry>,
    pub total_bytes: u64,
}

/// Download a 30-second preview for offline playback. Full streaming tracks are
/// refused by the core (see `cache::cache_preview`) — the licence covers
/// streaming, not saving.
#[tauri::command]
pub async fn download_track(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    track: Track,
) -> Result<String, String> {
    let file = crate::cache::cache_preview(&track, &state.cache_dir).await?;
    if let Some(parent) = file.parent() {
        let _ = window.asset_protocol_scope().allow_directory(parent, false);
    }
    // Remember the metadata so the Downloads screen can show a real title.
    state
        .db
        .set_setting(&format!("download:{}", track.id), &serde_json::to_string(&track).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(asset_url(&file.to_string_lossy()))
}

#[tauri::command]
pub fn downloads(state: State<'_, AppState>) -> CacheSummary {
    let files = crate::cache::cached_files(&state.cache_dir);
    let mut entries = Vec::new();
    let mut total = 0u64;
    for (name, bytes, cached_at) in files {
        total += bytes;
        let track_id = name.replace('_', ":");
        // The on-disk name is lossy for ids containing '_'; fall back to the
        // stored settings key when the reconstructed id does not match.
        let track = state
            .db
            .setting(&format!("download:{track_id}"))
            .or_else(|| state.db.setting(&format!("download:{name}")))
            .and_then(|json| serde_json::from_str::<Track>(&json).ok());
        entries.push(CacheEntry {
            track_id,
            file: name,
            bytes,
            cached_at,
            track,
        });
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.cached_at));
    CacheSummary { entries, total_bytes: total }
}

#[tauri::command]
pub async fn remove_download(state: State<'_, AppState>, track_id: String) -> Result<(), String> {
    crate::cache::delete_cached(&track_id, &state.cache_dir);
    let _ = state.db.delete_setting(&format!("download:{track_id}"));
    Ok(())
}

#[tauri::command]
pub fn clear_downloads(state: State<'_, AppState>) -> u64 {
    crate::cache::clear_cache(&state.cache_dir)
}

/// Local playback of a cached preview (works with no connection).
#[tauri::command]
pub async fn cached_track_url(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    track_id: String,
) -> Result<String, String> {
    let dir = state.cache_dir.join("previews");
    let file = dir.join(format!(
        "{}.mp3",
        track_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    ));
    if !file.exists() {
        return Err("This track is not downloaded".into());
    }
    let _ = window.asset_protocol_scope().allow_directory(&dir, true);
    Ok(asset_url(&file.to_string_lossy()))
}

// ────────────────────────────── lyrics ───────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub text: Option<String>,
    pub source: String,
    pub note: Option<String>,
    /// Time-synced lines (`{ timeMs, text }`). Empty when the provider only has
    /// plain text, in which case the player renders `.text` without highlighting.
    pub synced: Vec<crate::providers::lyrics::LyricLine>,
    /// Attribution link, so the credit in the player can be clicked.
    pub source_url: Option<String>,
}

/// Lyrics, in priority order:
///   1. lyrics embedded in a local file (offline, instant);
///   2. LRCLIB, which returns real time-synced lyrics for streamed tracks.
///
/// A miss stays a miss: `note` explains it rather than inventing text.
#[tauri::command]
pub async fn lyrics(state: State<'_, AppState>, track: Track) -> Result<LyricsResult, String> {
    let _ = &state;
    if track.provider == "local" {
        if let Some(text) = crate::cache::lyrics_for(&track) {
            return Ok(LyricsResult {
                text: Some(text),
                source: "embedded".into(),
                note: None,
                synced: Vec::new(),
                source_url: None,
            });
        }
        return Ok(LyricsResult {
            text: None,
            source: "embedded".into(),
            note: Some("This file has no embedded lyrics.".into()),
            synced: Vec::new(),
            source_url: None,
        });
    }

    // Streamed track: ask LRCLIB. A network failure is reported as such, and a
    // clean miss is reported as "not in the database".
    match crate::providers::lyrics::LrcLib
        .lookup(
            &track.title,
            &track.artist,
            if track.album.is_empty() { None } else { Some(track.album.as_str()) },
            track.duration_ms,
            false,
        )
        .await
    {
        Ok(Some(found)) => Ok(LyricsResult {
            text: found.plain,
            source: found.source,
            note: None,
            synced: found.synced,
            source_url: found.url,
        }),
        Ok(None) => Ok(LyricsResult {
            text: None,
            source: "lrclib".into(),
            note: Some("No lyrics in the LRCLIB database for this track yet.".into()),
            synced: Vec::new(),
            source_url: None,
        }),
        Err(e) => Ok(LyricsResult {
            text: None,
            source: "lrclib".into(),
            note: Some(format!("Could not reach LRCLIB: {e}")),
            synced: Vec::new(),
            source_url: None,
        }),
    }
}

// ────────────────────────────── helpers used above ───────────────────────

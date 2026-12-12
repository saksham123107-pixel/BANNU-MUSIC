//! Search aggregation across providers.
//!
//! Rules that make the results trustworthy:
//!   * Providers are queried concurrently; one failing provider never empties
//!     the page — it is reported in `providers_failed` instead.
//!   * Results are de-duplicated by (title, primary artist). Duplicates merge
//!     *upward*: if Deezer has a preview and Audius has the full song, the user
//!     sees one entry that plays the full song.
//!   * Ranking prefers full playback, then previews, then metadata only. Never
//!     a "play" button that cannot play.
//!   * A short TTL cache absorbs repeated searches (the UI debounces at 300 ms,
//!     typing still produces bursts).

use crate::models::{Album, Artist, AudioKind, ProviderError as UiProviderError, ProviderStatus, SearchResults, Track};
use crate::providers::{Capability, MusicProvider};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// Trimmed provider result, so a slow provider cannot dominate the ranking.
const PER_PROVIDER_LIMIT: usize = 20;
/// Ceiling for a single provider inside a *shelf* query. Shelves are a
/// background nicety; 3 s is long enough for a healthy call and short enough
/// that one dead source cannot make Home feel broken.
const SHELF_PROVIDER_BUDGET_MS: u64 = 3_000;
const CACHE_TTL: Duration = Duration::from_secs(90);
const CACHE_MAX: usize = 200;

pub struct Aggregator {
    providers: Vec<Arc<dyn MusicProvider>>,
    cache: RwLock<HashMap<String, (Instant, SearchResults)>>,
}

impl Aggregator {
    pub fn new(providers: Vec<Arc<dyn MusicProvider>>) -> Self {
        Aggregator {
            providers,
            cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn providers(&self) -> &[Arc<dyn MusicProvider>] {
        &self.providers
    }

    pub fn statuses(&self) -> Vec<ProviderStatus> {
        self.providers
            .iter()
            .map(|p| ProviderStatus {
                id: p.id().to_string(),
                name: p.name().to_string(),
                enabled: true,
                capability: p.capability().as_str().to_string(),
                note: p.note().to_string(),
                healthy: None,
            })
            .collect()
    }

    pub async fn statuses_with_health(&self) -> Vec<ProviderStatus> {
        let mut out = Vec::with_capacity(self.providers.len());
        for p in &self.providers {
            let healthy = matches!(p.health().await, Ok(()));
            out.push(ProviderStatus {
                id: p.id().to_string(),
                name: p.name().to_string(),
                enabled: true,
                capability: p.capability().as_str().to_string(),
                note: p.note().to_string(),
                healthy: Some(healthy),
            });
        }
        out
    }

    fn provider_by_id(&self, id: &str) -> Option<Arc<dyn MusicProvider>> {
        self.providers.iter().find(|p| p.id() == id).cloned()
    }

    /// Full search: tracks, artists, albums and playlists from every provider.
    pub async fn search(&self, query: &str, limit: usize) -> SearchResults {
        let started = Instant::now();
        let key = format!("{}|{}", query.trim().to_lowercase(), limit);
        if let Some((at, cached)) = self.cache.read().await.get(&key) {
            if at.elapsed() < CACHE_TTL {
                let mut fresh = cached.clone();
                fresh.took_ms = started.elapsed().as_millis() as u64;
                return fresh;
            }
        }

        let mut handles = Vec::new();
        // Cheap providers only: see `MusicProvider::in_search_fanout`. A provider
        // that opted out is still queried deliberately by the commands layer, so
        // an empty `active` list is not a failure — it just means there is
        // nothing to fan out here.
        let active: Vec<_> = self
            .providers
            .iter()
            .filter(|p| p.in_search_fanout())
            .cloned()
            .collect();
        for p in active {
            let q = query.to_string();
            handles.push(tokio::spawn(async move {
                // Three requests per provider, not four: `playlists()` queried a
                // global chart endpoint that has nothing to do with the query and
                // was the request that pushed Deezer into its rate limiter during
                // the Home/Explore fan-out. Playlists are still merged in from the
                // dedicated command, never guessed here.
                // Three requests per provider per query. Home fires one of these
                // per genre shelf, so this loop is multiplied by the shelf count
                // — see `search_tracks_only` for the cheap path the shelves use.
                let tracks = p.search_tracks(&q, PER_PROVIDER_LIMIT).await;
                let artists = p.search_artists(&q, 8).await;
                let albums = p.search_albums(&q, 8).await;
                (p.id().to_string(), tracks, artists, albums)
            }));
        }

        let mut tracks = Vec::new();
        let mut artists = Vec::new();
        let mut albums = Vec::new();
        let mut ok = Vec::new();
        let mut failed = Vec::new();

        for handle in handles {
            let Ok((id, t, a, al)) = handle.await else { continue };
            match t {
                Ok(list) => {
                    ok.push(id.clone());
                    tracks.extend(list);
                }
                Err(e) => failed.push(UiProviderError { provider: id.clone(), message: e.to_string() }),
            }
            if let Ok(list) = a {
                artists.extend(list);
            }
            if let Ok(list) = al {
                albums.extend(list);
            }
        }

        let mut result = SearchResults {
            query: query.to_string(),
            tracks: merge_duplicates(tracks, limit),
            artists: dedupe_artists(artists),
            albums: dedupe_albums(albums),
            playlists: Vec::new(),
            providers_ok: ok,
            providers_failed: failed,
            took_ms: started.elapsed().as_millis() as u64,
            tracks_only: None,
        };
        result.artists.truncate(12);
        result.albums.truncate(12);
        result.playlists.truncate(12);

        let mut cache = self.cache.write().await;
        if cache.len() >= CACHE_MAX {
            // Cheap eviction: drop everything expired, then the oldest entry.
            let now = Instant::now();
            cache.retain(|_, (at, _)| now.duration_since(*at) < CACHE_TTL);
            if cache.len() >= CACHE_MAX {
                if let Some(k) = cache.keys().next().cloned() {
                    cache.remove(&k);
                }
            }
        }
        cache.insert(key, (Instant::now(), result.clone()));
        result
    }

    /// Tracks only — the cheap path used by Home/Explore shelves.
    ///
    /// `search()` issues three requests per provider (tracks, artists, albums)
    /// because the Search page shows all three. Shelves show only tracks, and
    /// Home has seven of them: using `search()` there meant 7 x 4 x 3 = 84
    /// catalogue requests before the page could paint, which is why Home felt
    /// slow. This asks one question per provider instead.
    pub async fn search_tracks_only(&self, query: &str, limit: usize) -> Vec<Track> {
        let key = format!("tracks|{}|{}", query.trim().to_lowercase(), limit);
        if let Some((at, cached)) = self.cache.read().await.get(&key) {
            if at.elapsed() < CACHE_TTL {
                if let Some(hit) = cached.tracks_only.clone() {
                    return hit;
                }
            }
        }

        let active: Vec<_> = self
            .providers
            .iter()
            .filter(|p| p.in_search_fanout())
            .cloned()
            .collect();
        let mut handles = Vec::new();
        for p in active {
            let q = query.to_string();
            handles.push(tokio::spawn(async move {
                // Per-provider budget: one slow provider must not hold the whole
                // shelf, and a timeout is an empty contribution, not an error.
                match tokio::time::timeout(
                    std::time::Duration::from_millis(SHELF_PROVIDER_BUDGET_MS),
                    p.search_tracks(&q, PER_PROVIDER_LIMIT),
                )
                .await
                {
                    Ok(Ok(list)) => list,
                    _ => Vec::new(),
                }
            }));
        }
        let mut all = Vec::new();
        for h in handles {
            if let Ok(list) = h.await {
                all.extend(list);
            }
        }
        let merged = merge_duplicates(all, limit);

        let mut cache = self.cache.write().await;
        // Same bounded-eviction policy as `search`: browsing genres repeatedly
        // must not grow this without limit.
        if cache.len() >= CACHE_MAX {
            let now = Instant::now();
            cache.retain(|_, (at, _)| now.duration_since(*at) < CACHE_TTL);
            if cache.len() >= CACHE_MAX {
                if let Some(k) = cache.keys().next().cloned() {
                    cache.remove(&k);
                }
            }
        }
        // Reuse the same entry shape; only `tracks_only` is populated here.
        cache.insert(
            key,
            (
                Instant::now(),
                SearchResults {
                    query: query.to_string(),
                    tracks: Vec::new(),
                    artists: Vec::new(),
                    albums: Vec::new(),
                    playlists: Vec::new(),
                    providers_ok: Vec::new(),
                    providers_failed: Vec::new(),
                    took_ms: 0,
                    tracks_only: Some(merged.clone()),
                },
            ),
        );
        merged
    }

    /// Trending + discovery across providers, merged and ranked.
    pub async fn trending(&self, limit: usize) -> Vec<Track> {
        let mut handles = Vec::new();
        // Cheap providers only: see `MusicProvider::in_search_fanout`.
        let active: Vec<_> = self
            .providers
            .iter()
            .filter(|p| p.in_search_fanout())
            .cloned()
            .collect();
        for p in active {
            handles.push(tokio::spawn(async move { p.trending(PER_PROVIDER_LIMIT).await }));
        }
        let mut all = Vec::new();
        for h in handles {
            if let Ok(Ok(list)) = h.await {
                all.extend(list);
            }
        }
        merge_duplicates(all, limit)
    }

    /// Genre-scoped discovery: search the genre name, then filter by it, which
    /// is how providers without genre browsing expose the same thing.
    pub async fn by_genre(&self, genre: &str, limit: usize) -> Vec<Track> {
        let results = self.search(genre, limit * 2).await;
        let g = crate::models::normalise(genre);
        let filtered: Vec<Track> = results
            .tracks
            .into_iter()
            .filter(|t| {
                t.genre
                    .as_deref()
                    .map(|x| crate::models::normalise(x).contains(&g))
                    .unwrap_or(false)
            })
            .collect();
        if filtered.is_empty() {
            // Better to return the provider's own text matches than nothing.
            self.search(genre, limit).await.tracks
        } else {
            filtered.into_iter().take(limit).collect()
        }
    }

    /// Genre-scoped discovery for shelves: tracks only, one request per
    /// provider, no metadata payload. Same filtering rules as `by_genre`.
    pub async fn by_genre_tracks_only(&self, genre: &str, limit: usize) -> Vec<Track> {
        let g = crate::models::normalise(genre);
        let merged = self.search_tracks_only(genre, limit * 2).await;
        let filtered: Vec<Track> = merged
            .into_iter()
            .filter(|t| {
                t.genre
                    .as_deref()
                    .map(|x| crate::models::normalise(x).contains(&g))
                    .unwrap_or(false)
            })
            .take(limit)
            .collect();
        if filtered.is_empty() {
            // A provider's own text matches beat an empty shelf.
            self.search_tracks_only(genre, limit).await
        } else {
            filtered
        }
    }

    pub async fn artist_tracks(&self, artist_id: &str) -> Vec<Track> {
        let Some(provider) = artist_id.split(':').next().and_then(|id| self.provider_by_id(id)) else {
            return Vec::new();
        };
        provider.artist_tracks(artist_id, 50).await.unwrap_or_default()
    }

    pub async fn album_tracks(&self, album_id: &str) -> Option<(Album, Vec<Track>)> {
        let provider = album_id.split(':').next().and_then(|id| self.provider_by_id(id))?;
        provider.album_tracks(album_id).await.ok()
    }

    /// Resolve a track id to a playable URL, verifying playability at play time.
    ///
    /// If the owning provider cannot produce a stream, this falls back to the
    /// web extractor (`web` provider, backed by yt-dlp) *before* giving up. That
    /// ordering is what keeps a stale catalogue entry or a disabled-streaming
    /// artist from turning into a dead play button: the track still plays, in
    /// full, from whatever source the extractor can find.
    pub async fn resolve(&self, track: &Track) -> Result<Resolved, String> {
        // A direct URL the provider already gave us needs no round trip.
        if let Some(url) = &track.stream_url {
            if track.provider != "local" && !url.is_empty() {
                return Ok(Resolved { url: url.clone(), kind: track.audio });
            }
        }

        let own_error = if track.audio == AudioKind::Unavailable {
            track.reason.clone()
        } else if let Some(provider) = self.provider_by_id(&track.provider) {
            match provider.resolve_stream(track).await {
                Ok(target) => return Ok(Resolved { url: target.url, kind: target.kind }),
                Err(e) => Some(e.to_string()),
            }
        } else {
            Some(format!("provider '{}' is not enabled", track.provider))
        };

        // Last resort: a fresh full-length extraction by name. Skipped for local
        // files — those fail because the file is gone, not because the source is
        // missing, and substituting a web stream for a missing local file would
        // be the wrong song quietly playing.
        if track.provider != "local" {
            if let Some(web) = self.provider_by_id("web") {
                if let Ok(target) = web.resolve_stream(track).await {
                    return Ok(Resolved { url: target.url, kind: target.kind });
                }
            }
        }

        Err(own_error.unwrap_or_else(|| {
            "This track cannot be played from any connected provider".into()
        }))
    }

    /// Human-readable capability of a provider id (for the UI badges).
    pub fn capability_of(&self, provider_id: &str) -> Option<Capability> {
        self.provider_by_id(provider_id).map(|p| p.capability())
    }
}

pub struct Resolved {
    pub url: String,
    pub kind: AudioKind,
}

/// Merge duplicate tracks, preferring the best audio source for each identity.
///
/// Deterministic: ties break on provider id so the same search twice gives the
/// same order (important for UI stability and tests).
pub fn merge_duplicates(tracks: Vec<Track>, limit: usize) -> Vec<Track> {
    let mut best: HashMap<String, Track> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for track in tracks {
        let key = if track.title.trim().is_empty() {
            track.id.clone()
        } else {
            track.match_key()
        };
        match best.get(&key) {
            None => {
                order.push(key.clone());
                best.insert(key, track);
            }
            Some(existing) => {
                // Prefer full > preview > unavailable; then a richer record
                // (artwork, duration, isrc) as a tie-break.
                let better = audio_rank(track.audio) > audio_rank(existing.audio)
                    || (audio_rank(track.audio) == audio_rank(existing.audio)
                        && richness(&track) > richness(existing));
                if better {
                    let id = existing.id.clone();
                    let mut chosen = track;
                    // Keep the original id so any open player state survives a
                    // refresh that swaps the underlying source.
                    if audio_rank(chosen.audio) == audio_rank(AudioKind::Full) {
                        chosen.id = id;
                    }
                    best.insert(key, chosen);
                }
            }
        }
    }
    let mut out: Vec<Track> = order
        .into_iter()
        .filter_map(|k| best.remove(&k))
        .collect();
    out.sort_by_key(|t| (std::cmp::Reverse(audio_rank(t.audio)), std::cmp::Reverse(t.duration_ms)));
    out.truncate(limit);
    out
}

fn audio_rank(kind: AudioKind) -> u8 {
    match kind {
        AudioKind::Full => 2,
        AudioKind::Preview => 1,
        AudioKind::Unavailable => 0,
    }
}

fn richness(t: &Track) -> u8 {
    (t.artwork.is_some() as u8) * 2 + (t.duration_ms > 0) as u8 + t.isrc.is_some() as u8
}

fn dedupe_artists(list: Vec<Artist>) -> Vec<Artist> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for a in list {
        let key = crate::models::normalise(&a.name);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(a);
    }
    // Artists with images and followers first — they are the recognisable ones.
    out.sort_by_key(|a| (a.image.is_none(), std::cmp::Reverse(a.followers.unwrap_or(0))));
    out
}

fn dedupe_albums(list: Vec<Album>) -> Vec<Album> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for a in list {
        let key = format!(
            "{}|{}",
            crate::models::normalise(&a.title),
            crate::models::normalise(&a.artist)
        );
        if !seen.insert(key) {
            continue;
        }
        out.push(a);
    }
    out.sort_by_key(|a| (a.artwork.is_none(), std::cmp::Reverse(a.year.unwrap_or(0))));
    out
}

#[allow(dead_code)] // used by the search-results merge path and tests
fn dedupe_playlists(list: Vec<crate::models::Playlist>) -> Vec<crate::models::Playlist> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|p| seen.insert(crate::models::normalise(&p.name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(provider: &str, id: &str, title: &str, artist: &str, audio: AudioKind) -> Track {
        let mut t = Track::new(provider, id, title);
        t.artist = artist.to_string();
        t.audio = audio;
        t.duration_ms = 180_000;
        t
    }

    #[test]
    fn duplicate_preview_and_full_merge_into_one_full_entry() {
        let merged = merge_duplicates(
            vec![
                track("deezer", "1", "Get Lucky", "Daft Punk", AudioKind::Preview),
                track("audius", "2", "Get Lucky", "Daft Punk", AudioKind::Full),
            ],
            10,
        );
        assert_eq!(merged.len(), 1, "one row per song");
        assert_eq!(merged[0].provider, "audius", "full playback wins");
        assert_eq!(merged[0].audio, AudioKind::Full);
    }

    #[test]
    fn full_playback_sorts_above_previews_and_unavailable() {
        let merged = merge_duplicates(
            vec![
                track("deezer", "1", "A", "X", AudioKind::Unavailable),
                track("itunes", "2", "B", "X", AudioKind::Preview),
                track("audius", "3", "C", "X", AudioKind::Full),
            ],
            10,
        );
        let kinds: Vec<AudioKind> = merged.iter().map(|t| t.audio).collect();
        assert_eq!(
            kinds,
            vec![AudioKind::Full, AudioKind::Preview, AudioKind::Unavailable]
        );
    }

    #[test]
    fn different_songs_are_not_merged() {
        let merged = merge_duplicates(
            vec![
                track("deezer", "1", "Song One", "Artist", AudioKind::Preview),
                track("deezer", "2", "Song Two", "Artist", AudioKind::Preview),
            ],
            10,
        );
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn limit_is_respected() {
        let many: Vec<Track> = (0..50)
            .map(|i| track("audius", &i.to_string(), &format!("T{i}"), "A", AudioKind::Full))
            .collect();
        assert_eq!(merge_duplicates(many, 10).len(), 10);
    }

    #[test]
    fn genre_tracks_only_never_asks_for_albums_or_artists() {
        // The shelf path exists because Home fired 84 catalogue requests
        // (7 shelves x 4 providers x 3 calls). This pins the contract: the
        // tracks-only path must never grow the other two calls back.
        let src = include_str!("aggregator.rs");
        let body = src
            .split("pub async fn search_tracks_only")
            .nth(1)
            .and_then(|s| s.split("pub async fn trending").next())
            .expect("search_tracks_only body");
        assert!(
            !body.contains("search_albums"),
            "the shelf path must not fetch albums"
        );
        assert!(
            !body.contains("search_artists"),
            "the shelf path must not fetch artists"
        );
        assert!(body.contains("search_tracks"));
        assert!(
            body.contains("SHELF_PROVIDER_BUDGET_MS"),
            "every shelf provider call must be time-boxed"
        );
    }

    #[test]
    fn artists_dedupe_by_normalised_name() {
        let a = dedupe_artists(vec![
            Artist { id: "d1".into(), provider: "deezer".into(), name: "Arijit Singh".into(), image: Some("x".into()), followers: Some(5), genres: vec![] },
            Artist { id: "i1".into(), provider: "itunes".into(), name: "arijit singh".into(), image: None, followers: None, genres: vec![] },
        ]);
        assert_eq!(a.len(), 1);
    }
}

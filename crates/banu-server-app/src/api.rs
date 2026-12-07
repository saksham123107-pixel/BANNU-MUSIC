//! BANU MUSIC application: the HTTP API surface.
//!
//! Every read handler renders JSON straight from the in-memory catalog, so a
//! home screen is a single allocation-light pass — no database round trips.

use banu_core::catalog::fnv1a;
use banu_core::http::{Request, Response};
use banu_core::library::Library;
use banu_core::model::{Album, Artist, Track};
use banu_core::queue::Queue;
use banu_core::util::{json_escape, now_ms};
use banu_core::Catalog;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct App {
    pub catalog: Catalog,
    pub library: Library,
    pub queue: Queue,
    pub root: PathBuf,
    /// Rolling latency samples (microseconds) for /api/stats.
    pub latencies: std::sync::Mutex<Vec<u32>>,
}

impl App {
    pub fn new(root: PathBuf) -> Arc<App> {
        let raw = include_str!("../../../data/catalog.json");
        let (mut tracks, albums, artists) = parse_catalog(raw);
        // Tracks without a licensed stream fall back to the generated demo loop
        // for their genre, so every row in the UI is audible.
        let demo = genre_demo();
        for t in tracks.iter_mut() {
            if t.audio.is_none() {
                t.audio = demo.get(&t.genre).cloned();
            }
        }
        let catalog = Catalog::build(tracks, albums, artists);
        let library_path = root.join("data/library.json").to_string_lossy().into_owned();
        let library = Library::open(&library_path);
        Arc::new(App {
            catalog,
            library,
            queue: Queue::new(),
            root,
            latencies: std::sync::Mutex::new(Vec::with_capacity(512)),
        })
    }

    pub fn handle(&self, req: &Request) -> Response {
        let t0 = std::time::Instant::now();
        let resp = self.route(req);
        let us = t0.elapsed().as_micros() as u32;
        if let Ok(mut l) = self.latencies.lock() {
            if l.len() >= 512 {
                l.remove(0);
            }
            l.push(us);
        }
        resp
    }

    fn route(&self, req: &Request) -> Response {
        let path = req.path.as_str();
        let token = req.token();
        let user = token.as_deref().and_then(|t| self.library.user_for_token(t));
        let uid = user.as_ref().map(|u| u.id.clone());

        match (req.method.as_str(), path) {
            ("GET", "/api/health") => Response::json(format!(
                r#"{{"ok":true,"service":"banu-music","version":"{}","uptimeMs":{},"now":{}}}"#,
                env!("CARGO_PKG_VERSION"),
                now_ms(),
                now_ms()
            )),
            ("GET", "/api/stats") => self.stats(),
            ("GET", "/api/bootstrap") => self.bootstrap(uid.as_deref()),
            ("GET", "/api/home") => self.home(uid.as_deref()),
            ("GET", "/api/browse") => self.browse(),
            ("GET", "/api/search") => self.search(req, uid.as_deref()),
            ("GET", "/api/tracks") => self.tracks(req, uid.as_deref()),
            ("POST", "/api/auth/signup") => self.signup(req),
            ("POST", "/api/auth/login") => self.login(req),
            ("GET", "/api/auth/me") => match &user {
                Some(u) => Response::json(format!(
                    r#"{{"id":"{}","email":"{}","name":"{}","demo":{},"token":"{}"}}"#,
                    json_escape(&u.id),
                    json_escape(&u.email),
                    json_escape(&u.name),
                    u.demo,
                    json_escape(&u.token)
                )),
                None => Response::error(401, "not signed in"),
            },
            ("GET", "/api/me/library") => self.my_library(uid.as_deref()),
            ("GET", "/api/me/recent") => self.recent(uid.as_deref()),
            ("POST", "/api/me/import") => self.import(req, uid.as_deref()),
            ("GET", "/api/queue") => self.queue_state(),
            ("POST", "/api/queue") => self.queue_set(req, uid.as_deref()),
            ("POST", "/api/queue/play") => self.queue_play(req, uid.as_deref()),
            ("POST", "/api/me/play") => self.record_play(req, uid.as_deref()),
            ("GET", "/api/playlists") => self.list_playlists(uid.as_deref()),
            ("POST", "/api/playlists") => self.create_playlist(req, uid.as_deref()),
            ("GET", "/api/playlist") => self.get_playlist(req, uid.as_deref()),
            _ => self.dynamic(req, uid.as_deref()),
        }
    }

    fn dynamic(&self, req: &Request, uid: Option<&str>) -> Response {
        let path = req.path.as_str();
        match (req.method.as_str(), path) {
            ("POST", "/api/queue/next") => self.queue_step(true),
            ("POST", "/api/queue/prev") => self.queue_step(false),
            ("POST", "/api/playlist/tracks") => self.playlist_tracks(req, uid),
            ("POST", "/api/playlist/rename") => self.playlist_rename(req, uid),
            ("POST", "/api/playlist/delete") => self.playlist_delete(req, uid),
            _ => {
                if let Some(id) = path.strip_prefix("/api/track/") {
                    return self.track(id, uid);
                }
                if let Some(id) = path.strip_prefix("/api/album/") {
                    return self.album(id, uid);
                }
                if let Some(id) = path.strip_prefix("/api/artist/") {
                    return self.artist(id, uid);
                }
                if let Some(id) = path.strip_prefix("/api/genre/") {
                    return self.genre_row(&banu_core::util::percent_decode(id), uid);
                }
                if let Some(id) = path.strip_prefix("/api/like/") {
                    let track = banu_core::util::percent_decode(id);
                    return self.like(&track, req, uid);
                }
                if path.starts_with("/api/cover/") {
                    return self.cover(req);
                }
                if path.starts_with("/media/") {
                    return self.static_file(req);
                }
                if path == "/" || path.is_empty() {
                    // "/web/" resolves to its index.html (see serve_path).
                    return Response::redirect("/web/");
                }
                if !path.starts_with("/api/") {
                    return self.asset(req);
                }
                Response::error(404, "no such endpoint")
            }
        }
    }

    // ---------------- read endpoints ----------------

    fn stats(&self) -> Response {
        let mut l = self.latencies.lock().map(|l| l.clone()).unwrap_or_default();
        l.sort_unstable();
        let n = l.len();
        let pct = |p: f64| -> u32 {
            if n == 0 {
                return 0;
            }
            l[(((n as f64) * p) as usize).min(n - 1)]
        };
        let avg = if n == 0 { 0 } else { l.iter().map(|x| *x as u64).sum::<u64>() as u32 / n as u32 };
        Response::json(format!(
            r#"{{"requests":{},"avgUs":{},"p50Us":{},"p95Us":{},"p99Us":{},"maxUs":{},"tracks":{},"albums":{},"artists":{}}}"#,
            n,
            avg,
            pct(0.50),
            pct(0.95),
            pct(0.99),
            l.last().copied().unwrap_or(0),
            self.catalog.tracks.len(),
            self.catalog.albums.len(),
            self.catalog.artists.len()
        ))
    }

    fn track_json(&self, t: &Track, uid: Option<&str>) -> String {
        let liked = self.library.is_liked(uid, &t.id);
        let plays = self.library.play_count(uid, &t.id);
        t.to_json(liked, plays)
    }

    fn tracks_json(&self, tracks: Vec<&Track>, uid: Option<&str>) -> String {
        let inner: Vec<String> = tracks.iter().map(|t| self.track_json(t, uid)).collect();
        format!("[{}]", inner.join(","))
    }

    fn albums_json(&self, albums: Vec<&Album>) -> String {
        let inner: Vec<String> = albums.iter().map(|a| a.to_json()).collect();
        format!("[{}]", inner.join(","))
    }

    fn artists_json(&self, artists: Vec<&Artist>) -> String {
        let inner: Vec<String> = artists.iter().map(|a| a.to_json()).collect();
        format!("[{}]", inner.join(","))
    }

    fn bootstrap(&self, uid: Option<&str>) -> Response {
        let name = uid
            .and_then(|u| self.library.user(u))
            .map(|u| u.name)
            .unwrap_or_else(|| "Guest".into());
        let body = format!(
            r#"{{"user":{{"name":"{}"}},"genres":{},"languages":{},"demoToken":"{}"}}"#,
            json_escape(&name),
            self.genres_json(),
            self.languages_json(),
            json_escape(&self.library.demo_token())
        );
        Response::json(body)
    }

    fn genres_json(&self) -> String {
        let g: Vec<String> = self
            .catalog
            .genres()
            .iter()
            .map(|(name, n)| format!(r#"{{"name":"{}","count":{},"cover":"/api/cover/genre-{}"}}"#, json_escape(*name), n, fnv1a(*name)))
            .collect();
        format!("[{}]", g.join(","))
    }

    fn languages_json(&self) -> String {
        let g: Vec<String> = self
            .catalog
            .languages()
            .iter()
            .map(|(name, n)| format!(r#"{{"name":"{}","count":{}}}"#, json_escape(*name), n))
            .collect();
        format!("[{}]", g.join(","))
    }

    fn row(&self, title: &str, kind: &str, uid: Option<&str>, tracks: Vec<&Track>) -> String {
        format!(
            r#"{{"title":"{}","kind":"{}","tracks":{}}}"#,
            json_escape(title),
            kind,
            self.tracks_json(tracks, uid)
        )
    }

    fn home(&self, uid: Option<&str>) -> Response {
        let mut rows: Vec<String> = Vec::new();
        rows.push(self.row("Made for you", "made", uid, self.catalog.top_tracks(12)));
        rows.push(self.row("Trending now", "trending", uid, self.mix(7, 12, uid)));
        rows.push(self.row("Bollywood hits", "genre", uid, self.catalog.tracks_by_genre("Bollywood", 12)));
        rows.push(self.row("Punjabi pop", "genre", uid, self.catalog.tracks_by_genre("Punjabi Pop", 12)));
        rows.push(self.row("Lo-Fi study", "genre", uid, self.catalog.tracks_by_genre("Lo-Fi", 12)));
        rows.push(self.row("EDM drops", "genre", uid, self.catalog.tracks_by_genre("EDM", 12)));
        rows.push(self.row("Tamil melodies", "genre", uid, self.catalog.tracks_by_genre("Tamil Melody", 12)));
        rows.push(self.row("Late night R&B", "genre", uid, self.catalog.tracks_by_genre("R&B", 12)));

        let albums = self.catalog.albums.iter().take(16).fold(Vec::new(), |mut acc, a| {
            acc.push(a);
            acc
        });
        let albums_json = self.albums_json(albums);
        let artists = {
            let mut a: Vec<&Artist> = self.catalog.artists.iter().collect();
            a.sort_unstable_by(|x, y| y.monthly_listeners.cmp(&x.monthly_listeners));
            a.truncate(16);
            a
        };
        let artists_json = self.artists_json(artists);
        let body = format!(
            r#"{{"greeting":"{}","rows":[{}],"albums":{},"artists":{},"generatedAt":{}}}"#,
            self.greeting(),
            rows.join(","),
            albums_json,
            artists_json,
            now_ms()
        );
        Response::json(body)
    }

    fn greeting(&self) -> &'static str {
        let h = ((now_ms() / 3_600_000) + 1) % 24;
        if h < 12 {
            "Good morning"
        } else if h < 17 {
            "Good afternoon"
        } else if h < 21 {
            "Good evening"
        } else {
            "Good night"
        }
    }

    /// Deterministic daily shuffle so rows differ per day but are cacheable.
    fn mix(&self, salt: u32, n: usize, uid: Option<&str>) -> Vec<&Track> {
        let day = (now_ms() / 86_400_000) as u32;
        let mut v: Vec<(&Track, u32)> = self
            .catalog
            .tracks
            .iter()
            .map(|t| {
                let mut score = t.popularity as u32 * 2;
                if uid.is_some() {
                    score += 0;
                }
                (t, score + fnv1a(&format!("{}{}{}", t.id, salt, day)) % 60)
            })
            .collect();
        v.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().take(n).map(|(t, _)| t).collect()
    }

    fn browse(&self) -> Response {
        Response::json(format!(
            r#"{{"genres":{},"languages":{}}}"#,
            self.genres_json(),
            self.languages_json()
        ))
    }

    fn search(&self, req: &Request, uid: Option<&str>) -> Response {
        let q = req.param("q").unwrap_or_default();
        let limit: usize = req.param("limit").and_then(|l| l.parse().ok()).unwrap_or(20);
        let limit = limit.clamp(1, 100);
        let tracks = self.catalog.search_tracks(&q, limit);
        let albums = self.catalog.search_albums(&q, 6);
        let artists = self.catalog.search_artists(&q, 6);
        let genre_hit = self.catalog.genres().iter().any(|(g, _)| g.eq_ignore_ascii_case(q.trim()));
        let top_track = tracks.first().map(|t| self.track_json(t, uid));
        let body = format!(
            r#"{{"query":"{}","tracks":{},"albums":{},"artists":{},"top":{},"genre":{}}}"#,
            json_escape(&q),
            self.tracks_json(tracks.iter().copied().collect(), uid),
            self.albums_json(albums),
            self.artists_json(artists),
            top_track.unwrap_or_else(|| "null".into()),
            genre_hit
        );
        Response::json(body)
    }

    fn tracks(&self, req: &Request, uid: Option<&str>) -> Response {
        let mut v: Vec<&Track> = match req.param("genre") {
            Some(g) => self.catalog.tracks_by_genre(&g, 500),
            None => match req.param("language") {
                Some(l) => self.catalog.tracks_by_language(&l, 500),
                None => self.catalog.top_tracks(500),
            },
        };
        if let Some(id) = req.param("ids") {
            let wanted: Vec<&str> = id.split(',').collect();
            let mut out = Vec::new();
            for w in wanted {
                if let Some(t) = self.catalog.track(w) {
                    out.push(t);
                }
            }
            v = out;
        }
        Response::json(format!(r#"{{"tracks":{}}}"#, self.tracks_json(v, uid)))
    }

    fn track(&self, id: &str, uid: Option<&str>) -> Response {
        match self.catalog.track(id) {
            Some(t) => Response::json(self.track_json(t, uid)),
            None => Response::error(404, "track not found"),
        }
    }

    fn album(&self, id: &str, uid: Option<&str>) -> Response {
        match self.catalog.album(id) {
            Some(a) => {
                let tracks: Vec<&Track> = a
                    .tracks
                    .iter()
                    .filter_map(|t| self.catalog.track(t))
                    .collect();
                Response::json(format!(
                    r#"{{"album":{},"tracks":{}}}"#,
                    a.to_json(),
                    self.tracks_json(tracks, uid)
                ))
            }
            None => Response::error(404, "album not found"),
        }
    }

    fn artist(&self, id: &str, uid: Option<&str>) -> Response {
        match self.catalog.artist(id) {
            Some(a) => {
                let top = self.catalog.tracks_for_artist(id);
                let albums = self.catalog.albums_for_artist(id);
                Response::json(format!(
                    r#"{{"artist":{},"topTracks":{},"albums":{}}}"#,
                    a.to_json(),
                    self.tracks_json(top.iter().take(10).copied().collect(), uid),
                    self.albums_json(albums)
                ))
            }
            None => Response::error(404, "artist not found"),
        }
    }

    fn genre_row(&self, genre: &str, uid: Option<&str>) -> Response {
        let tracks = self.catalog.tracks_by_genre(genre, 100);
        Response::json(self.row(genre, "genre", uid, tracks))
    }

    // ---------------- auth ----------------

    fn signup(&self, req: &Request) -> Response {
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let email = j.get("email").and_then(|v| v.str()).unwrap_or("");
        let password = j.get("password").and_then(|v| v.str()).unwrap_or("");
        let name = j.get("name").and_then(|v| v.str()).unwrap_or("");
        match self.library.signup(email, password, name) {
            Ok(token) => Response::json(format!(r#"{{"token":"{}"}}"#, json_escape(&token))),
            Err(e) => Response::error(400, &e),
        }
    }

    fn login(&self, req: &Request) -> Response {
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let email = j.get("email").and_then(|v| v.str()).unwrap_or("");
        let password = j.get("password").and_then(|v| v.str()).unwrap_or("");
        match self.library.login(email, password) {
            Ok(token) => Response::json(format!(r#"{{"token":"{}"}}"#, json_escape(&token))),
            Err(e) => Response::error(401, &e),
        }
    }

    // ---------------- user library ----------------

    fn my_library(&self, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in to see your library") };
        let likes = self.library.likes(uid);
        let tracks: Vec<&Track> = likes.iter().filter_map(|t| self.catalog.track(t)).collect();
        let playlists = self.playlists_for(uid);
        let genres = self.library.top_genres(uid, 6);
        let g: Vec<String> = genres
            .iter()
            .map(|(k, v)| format!(r#"{{"name":"{}","plays":{}}}"#, json_escape(k), v))
            .collect();
        Response::json(format!(
            r#"{{"likedTracks":{},"playlists":{},"topGenres":[{}]}}"#,
            self.tracks_json(tracks, Some(uid)),
            playlists,
            g.join(",")
        ))
    }

    fn recent(&self, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::json(r#"{"tracks":[]}"#.into()) };
        let hist = self.library.history(uid, 50);
        let mut seen = std::collections::HashSet::new();
        let tracks: Vec<&Track> = hist
            .iter()
            .filter_map(|h| {
                if seen.insert(h.track_id.clone()) {
                    self.catalog.track(&h.track_id)
                } else {
                    None
                }
            })
            .collect();
        Response::json(format!(r#"{{"tracks":{}}}"#, self.tracks_json(tracks, Some(uid))))
    }

    fn import(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in to import") };
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let mut ids: Vec<String> = Vec::new();
        if let Some(list) = j.get("trackIds") {
            for v in list.arr() {
                if let Some(s) = v.str() {
                    if self.catalog.track(s).is_some() {
                        ids.push(s.to_string());
                    }
                }
            }
        }
        if let Some(csv) = j.get("csv").and_then(|v| v.str()) {
            // Accept a Spotify "Liked Songs.csv" export: match by title+artist.
            for line in csv.lines().skip(1) {
                let cols = split_csv(line);
                if cols.len() < 2 {
                    continue;
                }
                // Spotify exports "Track Name, Artist Name, Album Name, ..."
                // but some tools prepend a row number, so try both layouts.
                let layouts = [(0usize, 1usize), (1, 2)];
                for (tc, ac) in layouts {
                    if cols.len() <= tc.max(ac) {
                        continue;
                    }
                    let title = norm_title(&cols[tc]);
                    let artist = norm_title(&cols[ac]);
                    let by_both = self.catalog.tracks.iter().find(|t| {
                        norm_title(&t.title) == title && norm_title(&t.artist) == artist
                    });
                    let by_title = self
                        .catalog
                        .tracks
                        .iter()
                        .find(|t| norm_title(&t.title) == title);
                    if let Some(t) = by_both.or(by_title) {
                        ids.push(t.id.clone());
                        break;
                    }
                }
            }
        }
        let (imported, skipped) = self.library.import_tracks(uid, &ids);
        Response::json(format!(
            r#"{{"imported":{},"skipped":{},"matched":{}}}"#,
            imported,
            skipped,
            ids.len()
        ))
    }

    fn like(&self, track: &str, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in to like songs") };
        if self.catalog.track(track).is_none() {
            return Response::error(404, "track not found");
        }
        // POST /api/like/:id with {"liked": bool} toggles explicitly;
        // PUT likes, DELETE unlikes (idempotent REST style).
        let body_liked = req
            .json()
            .and_then(|j| j.get("liked").and_then(|v| v.bool()));
        let liked = match req.method.as_str() {
            "DELETE" => false,
            "PUT" => body_liked.unwrap_or(true),
            _ => body_liked.unwrap_or(true),
        };
        let now = self.library.set_like(uid, track, liked);
        Response::json(format!(r#"{{"trackId":"{}","liked":{}}}"#, json_escape(track), now))
    }

    fn record_play(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let Some(id) = j.get("trackId").and_then(|v| v.str()) else {
            return Response::error(400, "trackId required");
        };
        let Some(t) = self.catalog.track(id) else { return Response::error(404, "track not found") };
        let ms = j.get("ms").and_then(|v| v.u64()).unwrap_or(0) as u32;
        self.library.add_play(uid, id, &t.genre, ms);
        Response::json(format!(r#"{{"ok":true,"plays":{}}}"#, self.library.play_count(uid, id)))
    }

    // ---------------- queue ----------------

    fn queue_state(&self) -> Response {
        let snap = self.queue.snapshot();
        let tracks: Vec<String> = snap
            .track_ids
            .iter()
            .filter_map(|id| self.catalog.track(id))
            .map(|t| t.to_json(false, 0))
            .collect();
        Response::json(format!(
            r#"{{"trackIds":{},"index":{},"playing":{},"positionMs":{},"context":"{}","version":{},"tracks":[{}]}}"#,
            str_array(&snap.track_ids),
            snap.index,
            snap.playing,
            snap.position_ms,
            json_escape(&snap.context),
            snap.version,
            tracks.join(",")
        ))
    }

    fn queue_set(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let ids = read_ids(&j, "trackIds");
        let start = j.get("index").and_then(|v| v.u64()).unwrap_or(0) as usize;
        let context = j.get("context").and_then(|v| v.str()).unwrap_or("queue");
        self.queue.set(ids, start, context);
        self.queue_state_authed(uid)
    }

    fn queue_state_authed(&self, _uid: Option<&str>) -> Response {
        self.queue_state()
    }

    fn queue_step(&self, forward: bool) -> Response {
        let id = if forward { self.queue.next() } else { self.queue.prev() };
        self.queue_state_with_now(id)
    }

    fn queue_play(&self, req: &Request, _uid: Option<&str>) -> Response {
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        if let Some(index) = j.get("index").and_then(|v| v.u64()) {
            let id = self.queue.jump(index as usize);
            return self.queue_state_with_now(id);
        }
        if let Some(playing) = j.get("playing").and_then(|v| v.bool()) {
            self.queue.set_playing(playing);
        }
        if let Some(pos) = j.get("positionMs").and_then(|v| v.u64()) {
            self.queue.set_position(pos as u32);
        }
        self.queue_state()
    }

    fn queue_state_with_now(&self, _id: Option<String>) -> Response {
        self.queue_state()
    }

    // ---------------- playlists ----------------

    fn playlists_for(&self, uid: &str) -> String {
        let pls = self.library.playlists_for(uid);
        let inner: Vec<String> = pls
            .iter()
            .map(|p| {
                let cover = p
                    .track_ids
                    .first()
                    .and_then(|t| self.catalog.track(t))
                    .map(|t| format!("/api/cover/{}", t.id))
                    .unwrap_or_else(|| format!("/api/cover/{}", p.id));
                format!(
                    r#"{{"id":"{}","name":"{}","description":"{}","trackCount":{},"cover":"{}","created":"{}"}}"#,
                    json_escape(&p.id),
                    json_escape(&p.name),
                    json_escape(&p.description),
                    p.track_ids.len(),
                    json_escape(&cover),
                    json_escape(&p.created)
                )
            })
            .collect();
        format!("[{}]", inner.join(","))
    }

    fn list_playlists(&self, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::json("[]".into()) };
        Response::json(self.playlists_for(uid))
    }

    fn create_playlist(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in to create playlists") };
        let j = req.json().unwrap_or(banu_core::util::Json::Null);
        let name = j.get("name").and_then(|v| v.str()).unwrap_or("My Playlist");
        let desc = j.get("description").and_then(|v| v.str()).unwrap_or("");
        let pl = self.library.create_playlist(uid, name, desc);
        Response::json(format!(
            r#"{{"id":"{}","name":"{}"}}"#,
            json_escape(&pl.id),
            json_escape(&pl.name)
        ))
    }

    fn get_playlist(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(id) = req.param("id") else { return Response::error(400, "id required") };
        let Some(p) = self.library.playlist(&id) else {
            return Response::error(404, "playlist not found");
        };
        let tracks: Vec<&Track> = p
            .track_ids
            .iter()
            .filter_map(|t| self.catalog.track(t))
            .collect();
        Response::json(format!(
            r#"{{"id":"{}","name":"{}","description":"{}","created":"{}","owner":"{}","tracks":{}}}"#,
            json_escape(&p.id),
            json_escape(&p.name),
            json_escape(&p.description),
            json_escape(&p.created),
            json_escape(&p.owner),
            self.tracks_json(tracks, uid)
        ))
    }

    fn playlist_tracks(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in first") };
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let Some(id) = j.get("playlistId").and_then(|v| v.str()) else {
            return Response::error(400, "playlistId required")
        };
        let Some(p) = self.library.playlist(&id) else { return Response::error(404, "playlist not found") };
        if p.owner != uid {
            return Response::error(403, "not your playlist");
        }
        let action = j.get("action").and_then(|v| v.str()).unwrap_or("add");
        let track = j.get("trackId").and_then(|v| v.str()).unwrap_or("");
        match action {
            "add" => {
                if self.catalog.track(track).is_none() {
                    return Response::error(404, "track not found");
                }
                self.library.add_to_playlist(&id, track);
            }
            "remove" => {
                let index = j.get("index").and_then(|v| v.u64()).map(|v| v as usize);
                self.library.remove_from_playlist(&id, track, index);
            }
            _ => return Response::error(400, "unknown action"),
        }
        self.get_playlist(&Request {
            method: "GET".to_string(),
            path: "/api/playlist".to_string(),
            query: vec![("id".to_string(), id.to_string())],
            headers: vec![],
            body: vec![],
            peer: String::new(),
        }, Some(uid))
    }

    fn playlist_rename(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in first") };
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let Some(id) = j.get("playlistId").and_then(|v| v.str()).map(|s| s.to_string()) else {
            return Response::error(400, "playlistId required")
        };
        let Some(p) = self.library.playlist(&id) else { return Response::error(404, "playlist not found") };
        if p.owner != uid {
            return Response::error(403, "not your playlist");
        }
        let name = j.get("name").and_then(|v| v.str()).unwrap_or("");
        let desc = j.get("description").and_then(|v| v.str());
        self.library.rename_playlist(&id, name, desc);
        Response::json(r#"{"ok":true}"#.into())
    }

    fn playlist_delete(&self, req: &Request, uid: Option<&str>) -> Response {
        let Some(uid) = uid else { return Response::error(401, "sign in first") };
        let Some(j) = req.json() else { return Response::error(400, "invalid JSON") };
        let Some(id) = j.get("playlistId").and_then(|v| v.str()).map(|s| s.to_string()) else {
            return Response::error(400, "playlistId required")
        };
        let Some(p) = self.library.playlist(&id) else { return Response::error(404, "playlist not found") };
        if p.owner != uid {
            return Response::error(403, "not your playlist");
        }
        self.library.delete_playlist(&id);
        Response::json(r#"{"ok":true}"#.into())
    }

    // ---------------- artwork (generated SVG) ----------------

    fn cover(&self, req: &Request) -> Response {
        let key = req.path.trim_start_matches("/api/cover/");
        let key = key.split('/').next().unwrap_or("").to_string();
        // A stable hue per id gives every track/album/artist a distinct cover
        // with no image files to ship.
        let label = if let Some(t) = self.catalog.track(&key) {
            t.title.clone()
        } else if let Some(al) = self.catalog.album(&key) {
            al.title.clone()
        } else if let Some(ar) = self.catalog.artist(&key) {
            ar.name.clone()
        } else {
            key.replace('-', " ")
        };
        let a = fnv1a(&key) % 360;
        let b = (a + 48) % 360;
        let initials: String = label
            .split_whitespace()
            .take(2)
            .filter_map(|w| w.chars().next())
            .collect::<String>()
            .to_uppercase();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl({a},78%,52%)"/><stop offset="1" stop-color="hsl({b},72%,28%)"/></linearGradient><radialGradient id="r" cx="0.28" cy="0.2" r="0.85"><stop offset="0" stop-color="#fff" stop-opacity="0.28"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient></defs><rect width="512" height="512" fill="url(#g)"/><rect width="512" height="512" fill="url(#r)"/><circle cx="256" cy="256" r="150" fill="none" stroke="#fff" stroke-opacity="0.16" stroke-width="2"/><circle cx="256" cy="256" r="96" fill="none" stroke="#fff" stroke-opacity="0.12" stroke-width="2"/><text x="256" y="256" text-anchor="middle" dominant-baseline="central" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="150" font-weight="800" fill="#fff" fill-opacity="0.94" letter-spacing="-4">{initials}</text></svg>"##,
            a = a,
            b = b,
            initials = json_escape(&initials)
        );
        let mut r = Response::new(200, "image/svg+xml", svg.into_bytes());
        r.cache = "public, max-age=604800";
        r
    }

    // ---------------- static files ----------------

    fn static_file(&self, req: &Request) -> Response {
        let rel = req.path.trim_start_matches('/').replace("..", "");
        let path = self.root.join(&rel);
        serve_path(&path)
    }

    fn asset(&self, req: &Request) -> Response {
        let rel = req.path.trim_start_matches('/').replace("..", "");
        let candidates = [self.root.join("web").join(&rel), self.root.join(&rel)];
        for c in candidates.iter() {
            if c.is_file() || c.is_dir() {
                return serve_path(c);
            }
        }
        Response::error(404, "not found")
    }
}

fn serve_path(path: &std::path::Path) -> Response {
    // "/web/" (and any directory URL) resolves to its index.html, so the
    // Windows launcher and the PWA start_url both work.
    let resolved: std::path::PathBuf = if path.is_dir() {
        path.join("index.html")
    } else {
        path.to_path_buf()
    };
    let Ok(bytes) = std::fs::read(&resolved) else {
        return Response::error(404, "not found");
    };
    let path = resolved.as_path();
    let ct = content_type(path);
    let mut r = Response::new(200, ct, bytes);
    if ct.starts_with("image/") || ct.starts_with("font/") || ct.contains("wasm") {
        r.cache = "public, max-age=604800";
    } else if ct.starts_with("audio/") {
        r.cache = "public, max-age=86400";
    } else {
        r.cache = "no-cache";
    }
    r
}

pub fn content_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn str_array(v: &[String]) -> String {
    let inner: Vec<String> = v.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
    format!("[{}]", inner.join(","))
}

fn read_ids(j: &banu_core::util::Json, key: &str) -> Vec<String> {
    j.get(key)
        .map(|v| {
            v.arr()
                .iter()
                .filter_map(|x| x.str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                out.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

fn norm_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse the bundled catalog JSON into model types.
pub fn parse_catalog(raw: &str) -> (Vec<Track>, Vec<Album>, Vec<Artist>) {
    use banu_core::util::Json;
    let mut tracks = Vec::new();
    let mut albums = Vec::new();
    let mut artists = Vec::new();
    let Some(j) = banu_core::util::parse_json(raw) else {
        return (tracks, albums, artists);
    };
    let s = |j: &Json, k: &str| -> String {
        j.get(k).and_then(|v| v.str()).unwrap_or("").to_string()
    };
    let n = |j: &Json, k: &str| -> u64 { j.get(k).and_then(|v| v.u64()).unwrap_or(0) };
    for a in j.get("artists").map(|v| v.arr()).unwrap_or(&[]) {
        artists.push(Artist {
            id: s(a, "id"),
            name: s(a, "name"),
            monthly_listeners: n(a, "monthlyListeners"),
            genres: a
                .get("genres")
                .map(|g| {
                    g.arr()
                        .iter()
                        .filter_map(|x| x.str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    for a in j.get("albums").map(|v| v.arr()).unwrap_or(&[]) {
        albums.push(Album {
            id: s(a, "id"),
            title: s(a, "title"),
            artist: s(a, "artist"),
            artist_id: s(a, "artistId"),
            year: n(a, "year") as u16,
            tracks: a
                .get("trackIds")
                .map(|t| {
                    t.arr()
                        .iter()
                        .filter_map(|x| x.str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    for t in j.get("tracks").map(|v| v.arr()).unwrap_or(&[]) {
        tracks.push(Track {
            id: s(t, "id"),
            title: s(t, "title"),
            artist_id: s(t, "artistId"),
            artist: s(t, "artist"),
            album_id: s(t, "albumId"),
            album: s(t, "album"),
            duration_ms: n(t, "durationMs") as u32,
            genre: s(t, "genre"),
            language: s(t, "language"),
            year: n(t, "year") as u16,
            track_no: n(t, "trackNo") as u16,
            explicit: t.get("explicit").and_then(|v| v.bool()).unwrap_or(false),
            popularity: n(t, "popularity") as u8,
            audio: t.get("audio").and_then(|v| v.str()).map(|s| s.to_string()),
        });
    }
    (tracks, albums, artists)
}

/// Default genre → demo clip map, so every row is audible.
pub fn genre_demo() -> HashMap<String, String> {
    let raw = include_str!("../../../data/genre_demo.json");
    let mut map = HashMap::new();
    if let Some(j) = banu_core::util::parse_json(raw) {
        if let banu_core::util::Json::Obj(kv) = j {
            for (k, v) in kv {
                if let Some(s) = v.str() {
                    map.insert(k, s.to_string());
                }
            }
        }
    }
    map
}

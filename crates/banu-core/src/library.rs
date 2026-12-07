//! Users, likes, playlists, play counts and listening history.
//!
//! Everything lives in memory behind a single `RwLock` and is persisted to
//! `data/library.json` on every mutation (write-behind trick: a small file, so
//! a save is a few hundred microseconds; fine for a single-node deployment).

use crate::sha256;
use crate::util::{self, json_escape, new_id, now_rfc3339};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    pub salt: String,
    pub hash: String,
    pub created: String,
    pub demo: bool,
    pub token: String,
    pub likes: Vec<String>,
    pub history: Vec<HistoryEntry>,
    pub genres: HashMap<String, u64>,
    pub plays: u64,
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub track_id: String,
    pub at: String,
    pub ms: u32,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: String,
    pub owner: String,
    pub name: String,
    pub description: String,
    pub track_ids: Vec<String>,
    pub created: String,
    pub hue: u16,
}

#[derive(Default)]
struct Inner {
    users: HashMap<String, User>,
    /// token -> user id
    tokens: HashMap<String, String>,
    playlists: HashMap<String, Playlist>,
    /// track id -> play count (global, drives charts)
    plays: HashMap<String, u64>,
    /// (user, track) -> plays
    user_plays: HashMap<String, u64>,
}

pub struct Library {
    inner: RwLock<Inner>,
    counter: AtomicU64,
    path: String,
}

const COVER_HUES: [u16; 8] = [268, 330, 12, 190, 45, 300, 160, 220];

pub fn user_play_key(user: &str, track: &str) -> String {
    format!("{user}|{track}")
}

impl Library {
    pub fn open(path: &str) -> Self {
        let lib = Library {
            inner: RwLock::new(Inner::default()),
            counter: AtomicU64::new(1),
            path: path.to_string(),
        };
        lib.load();
        lib.seed_demo_user();
        lib
    }

    /// Lock helpers that survive a poisoned lock (a panic in one request must
    /// never take the whole library down).
    fn read_locked(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        match self.inner.read() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    fn write_locked(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        match self.inner.write() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    // ---------- persistence ----------

    fn save(&self) {
        let out = self.serialize();
        if let Some(dir) = std::path::Path::new(&self.path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = format!("{}.tmp", self.path);
        if std::fs::write(&tmp, out.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    /// Render the whole library as JSON. Runs under a read lock only.
    fn serialize(&self) -> String {
        let inner = self.read_locked();
        let mut out = String::with_capacity(4096);
        out.push_str("{\"users\":[");
        let mut first = true;
        for u in inner.users.values() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!(
                r#"{{"id":"{}","email":"{}","name":"{}","salt":"{}","hash":"{}","created":"{}","demo":{},"token":"{}","likes":{},"history":{},"genres":{},"plays":{}}}"#,
                json_escape(&u.id),
                json_escape(&u.email),
                json_escape(&u.name),
                json_escape(&u.salt),
                json_escape(&u.hash),
                json_escape(&u.created),
                u.demo,
                json_escape(&u.token),
                str_array(&u.likes),
                history_json(&u.history),
                genres_json(&u.genres),
                u.plays
            ));
        }
        out.push_str("],\"playlists\":[");
        let mut first = true;
        for p in inner.playlists.values() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!(
                r#"{{"id":"{}","owner":"{}","name":"{}","description":"{}","trackIds":{},"created":"{}","hue":{}}}"#,
                json_escape(&p.id),
                json_escape(&p.owner),
                json_escape(&p.name),
                json_escape(&p.description),
                str_array(&p.track_ids),
                json_escape(&p.created),
                p.hue
            ));
        }
        out.push_str("],\"plays\":{");
        let mut first = true;
        for (k, v) in inner.plays.iter() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("\"{}\":{}", json_escape(k), v));
        }
        out.push_str("},\"userPlays\":{");
        let mut first = true;
        for (k, v) in inner.user_plays.iter() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("\"{}\":{}", json_escape(k), v));
        }
        out.push_str("}}");
        out
    }

    fn load(&self) {
        let raw = match std::fs::read_to_string(&self.path) {
            Ok(r) => r,
            Err(_) => return,
        };
        let Some(json) = util::parse_json(&raw) else { return };
        {
        let mut inner = self.write_locked();
        let mut max_counter = 1u64;
        if let Some(users) = json.get("users") {
            for u in users.arr() {
                let id = u.get("id").and_then(|v| v.str()).unwrap_or("").to_string();
                if id.is_empty() {
                    continue;
                }
                let mut history = Vec::new();
                if let Some(h) = u.get("history") {
                    for e in h.arr() {
                        history.push(HistoryEntry {
                            track_id: e.get("trackId").and_then(|v| v.str()).unwrap_or("").into(),
                            at: e.get("at").and_then(|v| v.str()).unwrap_or("").into(),
                            ms: e.get("ms").and_then(|v| v.u64()).unwrap_or(0) as u32,
                        });
                    }
                }
                let mut genres = HashMap::new();
                if let Some(g) = u.get("genres") {
                    if let util::Json::Obj(kv) = g {
                        for (k, v) in kv {
                            if let Some(n) = v.u64() {
                                genres.insert(k.clone(), n);
                            }
                        }
                    }
                }
                let user = User {
                    id: id.clone(),
                    email: u.get("email").and_then(|v| v.str()).unwrap_or("").into(),
                    name: u.get("name").and_then(|v| v.str()).unwrap_or("").into(),
                    salt: u.get("salt").and_then(|v| v.str()).unwrap_or("").into(),
                    hash: u.get("hash").and_then(|v| v.str()).unwrap_or("").into(),
                    created: u.get("created").and_then(|v| v.str()).unwrap_or("").into(),
                    demo: u.get("demo").and_then(|v| v.bool()).unwrap_or(false),
                    token: u.get("token").and_then(|v| v.str()).unwrap_or("").into(),
                    likes: str_vec(u.get("likes")),
                    history,
                    genres,
                    plays: u.get("plays").and_then(|v| v.u64()).unwrap_or(0),
                };
                if !user.token.is_empty() {
                    inner.tokens.insert(user.token.clone(), id.clone());
                }
                inner.users.insert(id, user);
            }
        }
        if let Some(pls) = json.get("playlists") {
            for p in pls.arr() {
                let id = p.get("id").and_then(|v| v.str()).unwrap_or("").to_string();
                if id.is_empty() {
                    continue;
                }
                let pl = Playlist {
                    id: id.clone(),
                    owner: p.get("owner").and_then(|v| v.str()).unwrap_or("").into(),
                    name: p.get("name").and_then(|v| v.str()).unwrap_or("").into(),
                    description: p.get("description").and_then(|v| v.str()).unwrap_or("").into(),
                    track_ids: str_vec(p.get("trackIds")),
                    created: p.get("created").and_then(|v| v.str()).unwrap_or("").into(),
                    hue: p.get("hue").and_then(|v| v.u64()).unwrap_or(268) as u16,
                };
                max_counter += 1;
                inner.playlists.insert(id, pl);
            }
        }
        if let Some(plays) = json.get("plays") {
            if let util::Json::Obj(kv) = plays {
                for (k, v) in kv {
                    if let Some(n) = v.u64() {
                        inner.plays.insert(k.clone(), n);
                    }
                }
            }
        }
        if let Some(up) = json.get("userPlays") {
            if let util::Json::Obj(kv) = up {
                for (k, v) in kv {
                    if let Some(n) = v.u64() {
                        inner.user_plays.insert(k.clone(), n);
                    }
                }
            }
        }
        self.counter.store(max_counter + 1, Ordering::Relaxed);
        } // release the write lock before seeding / serving
    }

    fn seed_demo_user(&self) {
        let mut inner = self.write_locked();
        if inner.users.contains_key("u_demo") {
            return;
        }
        let salt = sha256::random_salt();
        let token = format!("demo-{}", sha256::hex(&sha256::sha256(salt.as_bytes())));
        let user = User {
            id: "u_demo".into(),
            email: "demo@banu.music".into(),
            name: "Demo Listener".into(),
            hash: sha256::hash_password(&salt, "banu"),
            salt,
            created: now_rfc3339(),
            demo: true,
            token: token.clone(),
            likes: Vec::new(),
            history: Vec::new(),
            genres: HashMap::new(),
            plays: 0,
        };
        inner.tokens.insert(token, user.id.clone());
        inner.users.insert(user.id.clone(), user);
    }

    // ---------- users ----------

    pub fn signup(&self, email: &str, password: &str, name: &str) -> Result<String, String> {
        let email = email.trim().to_lowercase();
        if !email.contains('@') || email.len() < 5 {
            return Err("enter a valid email address".into());
        }
        if password.len() < 4 {
            return Err("password must be at least 4 characters".into());
        }
        let mut inner = self.write_locked();
        if inner.users.values().any(|u| u.email == email) {
            return Err("an account with this email already exists".into());
        }
        let id = new_id("u", self.counter.fetch_add(1, Ordering::Relaxed));
        let salt = sha256::random_salt();
        let token = sha256::hex(&sha256::sha256(format!("{salt}{id}").as_bytes()));
        let user = User {
            id: id.clone(),
            email,
            name: if name.trim().is_empty() { "Listener".into() } else { name.trim().into() },
            hash: sha256::hash_password(&salt, password),
            salt,
            created: now_rfc3339(),
            demo: false,
            token: token.clone(),
            likes: Vec::new(),
            history: Vec::new(),
            genres: HashMap::new(),
            plays: 0,
        };
        inner.tokens.insert(token.clone(), id.clone());
        inner.users.insert(id, user);
        drop(inner);
        self.save();
        Ok(token)
    }

    pub fn login(&self, email: &str, password: &str) -> Result<String, String> {
        let email = email.trim().to_lowercase();
        let inner = self.read_locked();
        let Some(u) = inner.users.values().find(|u| u.email == email) else {
            return Err("no account with that email".into());
        };
        let candidate = sha256::hash_password(&u.salt, password);
        if candidate != u.hash {
            return Err("wrong password".into());
        }
        Ok(u.token.clone())
    }

    pub fn user_for_token(&self, token: &str) -> Option<User> {
        let inner = self.read_locked();
        let uid = inner.tokens.get(token)?;
        inner.users.get(uid).cloned()
    }

    pub fn user(&self, id: &str) -> Option<User> {
        self.read_locked().users.get(id).cloned()
    }

    pub fn demo_token(&self) -> String {
        let inner = self.read_locked();
        inner
            .users
            .get("u_demo")
            .map(|u| u.token.clone())
            .unwrap_or_default()
    }

    /// Demo account: every visitor gets the same read-write sandbox library.
    pub fn is_liked(&self, user: Option<&str>, track: &str) -> bool {
        let inner = self.read_locked();
        match user {
            Some(u) => inner
                .users
                .get(u)
                .map(|x| x.likes.iter().any(|t| t == track))
                .unwrap_or(false),
            None => false,
        }
    }

    pub fn set_like(&self, user: &str, track: &str, liked: bool) -> bool {
        {
            let mut inner = self.write_locked();
            let Some(u) = inner.users.get_mut(user) else { return false };
            if liked {
                if !u.likes.iter().any(|t| t == track) {
                    u.likes.insert(0, track.to_string());
                }
            } else {
                u.likes.retain(|t| t != track);
            }
        }
        self.save();
        liked
    }

    pub fn likes(&self, user: &str) -> Vec<String> {
        let inner = self.read_locked();
        inner.users.get(user).map(|u| u.likes.clone()).unwrap_or_default()
    }

    pub fn add_play(&self, user: Option<&str>, track: &str, genre: &str, ms: u32) {
        {
            let mut inner = self.write_locked();
            *inner.plays.entry(track.to_string()).or_insert(0) += 1;
            if let Some(uid) = user {
                if let Some(u) = inner.users.get_mut(uid) {
                    u.plays += 1;
                    *u.genres.entry(genre.to_string()).or_insert(0) += 1;
                    u.history.insert(
                        0,
                        HistoryEntry {
                            track_id: track.to_string(),
                            at: now_rfc3339(),
                            ms,
                        },
                    );
                    u.history.truncate(200);
                }
                *inner
                    .user_plays
                    .entry(user_play_key(uid, track))
                    .or_insert(0) += 1;
            }
        }
        self.save();
    }

    pub fn play_counts(&self) -> HashMap<String, u64> {
        self.read_locked().plays.clone()
    }

    pub fn play_count(&self, user: Option<&str>, track: &str) -> u64 {
        let inner = self.read_locked();
        match user {
            Some(uid) => *inner.user_plays.get(&user_play_key(uid, track)).unwrap_or(&0),
            None => *inner.plays.get(track).unwrap_or(&0),
        }
    }

    pub fn history(&self, user: &str, limit: usize) -> Vec<HistoryEntry> {
        let inner = self.read_locked();
        inner
            .users
            .get(user)
            .map(|u| u.history.iter().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    pub fn top_genres(&self, user: &str, limit: usize) -> Vec<(String, u64)> {
        let inner = self.read_locked();
        let Some(u) = inner.users.get(user) else { return Vec::new() };
        let mut v: Vec<(String, u64)> = u.genres.iter().map(|(k, v)| (k.clone(), *v)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(limit);
        v
    }

    /// One-time import of a Spotify export (Liked Songs.csv etc.).
    /// Returns (imported, skipped).
    pub fn import_tracks(&self, user: &str, track_ids: &[String]) -> (usize, usize) {
        let mut imported = 0;
        let mut skipped = 0;
        {
            let mut inner = self.write_locked();
            if !inner.users.contains_key(user) {
                return (0, 0);
            }
            let u = match inner.users.get_mut(user) {
                Some(u) => u,
                None => return (0, 0),
            };
            for id in track_ids {
                if u.likes.iter().any(|t| t == id) {
                    skipped += 1;
                } else {
                    u.likes.push(id.clone());
                    imported += 1;
                }
            }
        }
        self.save();
        (imported, skipped)
    }

    // ---------- playlists ----------

    pub fn create_playlist(&self, owner: &str, name: &str, description: &str) -> Playlist {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let pl = Playlist {
            id: new_id("pl", n),
            owner: owner.to_string(),
            name: if name.trim().is_empty() { "My Playlist".into() } else { name.trim().into() },
            description: description.trim().to_string(),
            track_ids: Vec::new(),
            created: now_rfc3339(),
            hue: COVER_HUES[(n as usize) % COVER_HUES.len()],
        };
        {
            let mut inner = self.write_locked();
            inner.playlists.insert(pl.id.clone(), pl.clone());
        }
        self.save();
        pl
    }

    pub fn playlist(&self, id: &str) -> Option<Playlist> {
        self.read_locked().playlists.get(id).cloned()
    }

    pub fn playlists_for(&self, owner: &str) -> Vec<Playlist> {
        let inner = self.read_locked();
        let mut v: Vec<Playlist> = inner
            .playlists
            .values()
            .filter(|p| p.owner == owner)
            .cloned()
            .collect();
        v.sort_by(|a, b| b.created.cmp(&a.created));
        v
    }

    pub fn add_to_playlist(&self, id: &str, track: &str) -> bool {
        {
            let mut inner = self.write_locked();
            let Some(p) = inner.playlists.get_mut(id) else { return false };
            if !p.track_ids.iter().any(|t| t == track) {
                p.track_ids.push(track.to_string());
            }
        }
        self.save();
        true
    }

    pub fn remove_from_playlist(&self, id: &str, track: &str, index: Option<usize>) -> bool {
        {
            let mut inner = self.write_locked();
            let Some(p) = inner.playlists.get_mut(id) else { return false };
            match index {
                Some(i) if i < p.track_ids.len() => {
                    p.track_ids.remove(i);
                }
                _ => p.track_ids.retain(|t| t != track),
            }
        }
        self.save();
        true
    }

    pub fn rename_playlist(&self, id: &str, name: &str, description: Option<&str>) -> bool {
        {
            let mut inner = self.write_locked();
            let Some(p) = inner.playlists.get_mut(id) else { return false };
            if !name.trim().is_empty() {
                p.name = name.trim().to_string();
            }
            if let Some(d) = description {
                p.description = d.trim().to_string();
            }
        }
        self.save();
        true
    }

    pub fn delete_playlist(&self, id: &str) -> bool {
        let removed = self.write_locked().playlists.remove(id).is_some();
        if removed {
            self.save();
        }
        removed
    }
}

fn str_array(v: &[String]) -> String {
    let inner: Vec<String> = v.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
    format!("[{}]", inner.join(","))
}

fn str_vec(j: Option<&util::Json>) -> Vec<String> {
    match j {
        Some(util::Json::Arr(a)) => a
            .iter()
            .filter_map(|v| v.str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

fn history_json(h: &[HistoryEntry]) -> String {
    let inner: Vec<String> = h
        .iter()
        .map(|e| {
            format!(
                r#"{{"trackId":"{}","at":"{}","ms":{}}}"#,
                json_escape(&e.track_id),
                json_escape(&e.at),
                e.ms
            )
        })
        .collect();
    format!("[{}]", inner.join(","))
}

fn genres_json(g: &HashMap<String, u64>) -> String {
    let inner: Vec<String> = g
        .iter()
        .map(|(k, v)| format!("\"{}\":{}", json_escape(k), v))
        .collect();
    format!("{{{}}}", inner.join(","))
}

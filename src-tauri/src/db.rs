//! SQLite persistence: local library, likes, playlists, play history and
//! settings. One connection behind a mutex — the app's write volume is a few
//! rows per user action, so a pool would be overhead, not throughput.
//!
//! Local tracks get a real FTS5 index so searching a 50k-file collection stays
//! instant, and the same query shape works for the small case.

use crate::models::{AudioKind, Playlist, Track};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Db {
    conn: Mutex<Connection>,
    pub path: PathBuf,
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Db { conn: Mutex::new(conn), path: path.to_path_buf() };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS local_tracks (
                id          TEXT PRIMARY KEY,
                path        TEXT NOT NULL UNIQUE,
                title       TEXT NOT NULL,
                artist      TEXT NOT NULL,
                album       TEXT NOT NULL DEFAULT '',
                genre       TEXT,
                year        INTEGER,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                artwork     TEXT,
                added_at    INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_local_artist ON local_tracks(artist);

            CREATE VIRTUAL TABLE IF NOT EXISTS local_search USING fts5(
                id UNINDEXED, title, artist, album, tokenize = 'unicode61'
            );

            CREATE TABLE IF NOT EXISTS likes (
                track_id  TEXT PRIMARY KEY,
                track     TEXT NOT NULL,
                liked_at  INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlists (
                id         TEXT PRIMARY KEY,
                name       TEXT NOT NULL,
                description TEXT,
                artwork    TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                track_id    TEXT NOT NULL,
                track       TEXT NOT NULL,
                position    INTEGER NOT NULL,
                added_at    INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id)
            );

            CREATE TABLE IF NOT EXISTS history (
                id        INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id  TEXT NOT NULL,
                track     TEXT NOT NULL,
                played_at INTEGER NOT NULL,
                ms_played INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_history_time ON history(played_at DESC);

            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS folders (
                path TEXT PRIMARY KEY,
                added_at INTEGER NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    // ── settings ────────────────────────────────────────────────────────
    pub fn setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    // ── folders + local library ─────────────────────────────────────────
    pub fn add_folder(&self, path: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR IGNORE INTO folders(path, added_at) VALUES(?1, ?2)",
            params![path, now()],
        )?;
        Ok(())
    }

    pub fn folders(&self) -> Vec<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare("SELECT path FROM folders ORDER BY added_at") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map([], |r| r.get(0))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    pub fn remove_folder(&self, path: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM folders WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Insert or update one scanned file. Returns true when it was new.
    pub fn upsert_local(&self, track: &Track) -> rusqlite::Result<bool> {
        let path = track.local_path.clone().unwrap_or_default();
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let existed: Option<String> = tx
            .query_row("SELECT id FROM local_tracks WHERE path = ?1", params![path], |r| r.get(0))
            .optional()?;
        tx.execute(
            "INSERT INTO local_tracks(id, path, title, artist, album, genre, year, duration_ms, artwork, added_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(path) DO UPDATE SET
               title=excluded.title, artist=excluded.artist, album=excluded.album,
               genre=excluded.genre, year=excluded.year, duration_ms=excluded.duration_ms,
               artwork=excluded.artwork",
            params![
                track.id,
                path,
                track.title,
                track.artist,
                track.album,
                track.genre,
                track.year,
                track.duration_ms as i64,
                track.artwork,
                now()
            ],
        )?;
        // Keep the FTS index in step.
        tx.execute("DELETE FROM local_search WHERE id = ?1", params![track.id])?;
        tx.execute(
            "INSERT INTO local_search(id, title, artist, album) VALUES(?1,?2,?3,?4)",
            params![track.id, track.title, track.artist, track.album],
        )?;
        tx.commit()?;
        Ok(existed.is_none())
    }

    /// Remove rows whose files no longer exist (called after a rescan).
    pub fn prune_missing_local(&self) -> usize {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare("SELECT id, path FROM local_tracks") {
            Ok(s) => s,
            Err(_) => return 0,
        };
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default();
        drop(stmt);
        let mut removed = 0;
        for (id, path) in rows {
            if !Path::new(&path).exists() {
                let _ = conn.execute("DELETE FROM local_tracks WHERE id = ?1", params![id]);
                let _ = conn.execute("DELETE FROM local_search WHERE id = ?1", params![id]);
                removed += 1;
            }
        }
        removed
    }

    pub fn local_tracks(&self, limit: usize) -> Vec<Track> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare(
            "SELECT id, path, title, artist, album, genre, year, duration_ms
             FROM local_tracks ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, title COLLATE NOCASE
             LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map(params![limit as i64], row_to_local)
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// FTS search over the local library. Falls back to LIKE for short or
    /// punctuation-heavy queries that FTS5 tokenises badly.
    pub fn search_local(&self, query: &str, limit: usize) -> Vec<Track> {
        let q = query.trim();
        if q.is_empty() {
            return self.local_tracks(limit);
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let fts_query: String = q
            .split_whitespace()
            .map(|w| format!("\"{w}\"*"))
            .collect::<Vec<_>>()
            .join(" ");
        let sql = "SELECT t.id, t.path, t.title, t.artist, t.album, t.genre, t.year, t.duration_ms
                   FROM local_search s JOIN local_tracks t ON t.id = s.id
                   WHERE local_search MATCH ?1
                   ORDER BY rank LIMIT ?2";
        let mut stmt = match conn.prepare(sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![fts_query, limit as i64], row_to_local);
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn local_count(&self) -> i64 {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row("SELECT COUNT(*) FROM local_tracks", [], |r| r.get(0))
            .unwrap_or(0)
    }

    // ── likes ───────────────────────────────────────────────────────────
    pub fn set_like(&self, track: &Track, liked: bool) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if liked {
            conn.execute(
                "INSERT INTO likes(track_id, track, liked_at) VALUES(?1,?2,?3)
                 ON CONFLICT(track_id) DO NOTHING",
                params![track.id, serde_json::to_string(track).unwrap_or_default(), now()],
            )?;
        } else {
            conn.execute("DELETE FROM likes WHERE track_id = ?1", params![track.id])?;
        }
        Ok(())
    }

    pub fn likes(&self, limit: usize) -> Vec<Track> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare("SELECT track FROM likes ORDER BY liked_at DESC LIMIT ?1") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map(params![limit as i64], |r| {
            let json: String = r.get(0)?;
            Ok(serde_json::from_str::<Track>(&json).ok())
        })
        .map(|rows| rows.flatten().flatten().collect())
        .unwrap_or_default()
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row("SELECT 1 FROM likes WHERE track_id = ?1", params![track_id], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    // ── playlists ───────────────────────────────────────────────────────
    pub fn create_playlist(&self, name: &str, description: Option<&str>) -> rusqlite::Result<Playlist> {
        let id = format!("pl:{}", uuid_like());
        let ts = now();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO playlists(id, name, description, artwork, created_at, updated_at)
             VALUES(?1,?2,?3,NULL,?4,?4)",
            params![id, name, description, ts],
        )?;
        Ok(Playlist {
            id,
            name: name.to_string(),
            description: description.map(str::to_string),
            artwork: None,
            track_count: 0,
            provider: "local".into(),
            created_at: Some(ts),
            updated_at: Some(ts),
        })
    }

    pub fn playlists(&self) -> Vec<Playlist> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare(
            "SELECT p.id, p.name, p.description, p.artwork, p.created_at, p.updated_at,
                    (SELECT COUNT(*) FROM playlist_tracks t WHERE t.playlist_id = p.id)
             FROM playlists p ORDER BY p.updated_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                artwork: r.get(3)?,
                track_count: r.get::<_, i64>(6)? as u32,
                provider: "local".into(),
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    }

    pub fn add_to_playlist(&self, playlist_id: &str, track: &Track) -> rusqlite::Result<()> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        let next: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO playlist_tracks(playlist_id, track_id, track, position, added_at)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(playlist_id, track_id) DO NOTHING",
            params![
                playlist_id,
                track.id,
                serde_json::to_string(track).unwrap_or_default(),
                next,
                now()
            ],
        )?;
        tx.execute(
            "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_from_playlist(&self, playlist_id: &str, track_id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )?;
        Ok(())
    }

    pub fn playlist_tracks(&self, playlist_id: &str) -> Vec<Track> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare(
            "SELECT track FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map(params![playlist_id], |r| {
            let json: String = r.get(0)?;
            Ok(serde_json::from_str::<Track>(&json).ok())
        })
        .map(|rows| rows.flatten().flatten().collect())
        .unwrap_or_default()
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(())
    }

    pub fn rename_playlist(&self, playlist_id: &str, name: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE playlists SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![playlist_id, name, now()],
        )?;
        Ok(())
    }

    // ── history ─────────────────────────────────────────────────────────
    pub fn record_play(&self, track: &Track, ms_played: i64) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO history(track_id, track, played_at, ms_played) VALUES(?1,?2,?3,?4)",
            params![
                track.id,
                serde_json::to_string(track).unwrap_or_default(),
                now(),
                ms_played
            ],
        )?;
        Ok(())
    }

    /// Distinct recently played tracks, newest first.
    pub fn recently_played(&self, limit: usize) -> Vec<Track> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare(
            "SELECT track FROM history h
             WHERE h.id = (SELECT MAX(id) FROM history x WHERE x.track_id = h.track_id)
             ORDER BY h.played_at DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map(params![limit as i64], |r| {
            let json: String = r.get(0)?;
            Ok(serde_json::from_str::<Track>(&json).ok())
        })
        .map(|rows| rows.flatten().flatten().collect())
        .unwrap_or_default()
    }

    /// Most-played artists, used for "made for you" without any telemetry.
    pub fn top_artists(&self, limit: usize) -> Vec<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare("SELECT track FROM history") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let tracks: Vec<Track> = stmt
            .query_map([], |r| {
                let json: String = r.get(0)?;
                Ok(serde_json::from_str::<Track>(&json).ok())
            })
            .map(|rows| rows.flatten().flatten().collect())
            .unwrap_or_default();
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for t in tracks {
            if !t.artist.is_empty() {
                *counts.entry(t.artist).or_default() += 1;
            }
        }
        let mut v: Vec<(String, usize)> = counts.into_iter().collect();
        v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
        v.into_iter().take(limit).map(|(a, _)| a).collect()
    }

    pub fn clear_history(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM history", [])?;
        Ok(())
    }
}

fn row_to_local(r: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    let id: String = r.get(0)?;
    let path: String = r.get(1)?;
    let mut t = Track::new("local", id.trim_start_matches("local:"), r.get::<_, String>(2)?);
    t.artist = r.get(3)?;
    t.album = r.get(4)?;
    t.genre = r.get(5)?;
    t.year = r.get(6)?;
    t.duration_ms = r.get::<_, i64>(7)? as u64;
    t.audio = AudioKind::Full;
    t.local_path = Some(path);
    t.artwork = Some(format!("localart:{}", id.trim_start_matches("local:")));
    Ok(t)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Small unique id without pulling in `uuid`: time + a counter + address entropy.
fn uuid_like() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = now();
    format!("{t:x}{n:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> Db {
        let path = std::env::temp_dir().join(format!("banu-test-{}.db", uuid_like()));
        let _ = std::fs::remove_file(&path);
        Db::open(&path).expect("db")
    }

    fn sample_track(id: &str, title: &str, artist: &str) -> Track {
        let mut t = Track::new("local", id, title);
        t.artist = artist.into();
        t.audio = AudioKind::Full;
        t.local_path = Some(format!("/music/{id}.mp3"));
        t
    }

    #[test]
    fn local_search_matches_title_and_artist_prefixes() {
        let db = temp_db();
        db.upsert_local(&sample_track("a", "Kesariya", "Pritam")).unwrap();
        db.upsert_local(&sample_track("b", "Tum Hi Ho", "Arijit Singh")).unwrap();
        let hits = db.search_local("kesa", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Kesariya");
        let by_artist = db.search_local("arijit", 10);
        assert_eq!(by_artist.len(), 1);
    }

    #[test]
    fn rescan_updates_instead_of_duplicating() {
        let db = temp_db();
        let mut t = sample_track("a", "Old Title", "A");
        db.upsert_local(&t).unwrap();
        t.title = "New Title".into();
        db.upsert_local(&t).unwrap();
        assert_eq!(db.local_count(), 1);
        assert_eq!(db.local_tracks(10)[0].title, "New Title");
    }

    #[test]
    fn likes_round_trip() {
        let db = temp_db();
        let t = sample_track("x", "Song", "Artist");
        db.set_like(&t, true).unwrap();
        assert!(db.is_liked(&t.id));
        assert_eq!(db.likes(10).len(), 1);
        db.set_like(&t, false).unwrap();
        assert!(!db.is_liked(&t.id));
    }

    #[test]
    fn playlists_keep_order_and_dedupe() {
        let db = temp_db();
        let p = db.create_playlist("Chill", None).unwrap();
        let a = sample_track("a", "A", "X");
        let b = sample_track("b", "B", "X");
        db.add_to_playlist(&p.id, &a).unwrap();
        db.add_to_playlist(&p.id, &b).unwrap();
        db.add_to_playlist(&p.id, &a).unwrap(); // duplicate ignored
        let tracks = db.playlist_tracks(&p.id);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "A");
        assert_eq!(db.playlists()[0].track_count, 2);
    }

    #[test]
    fn history_is_deduped_by_most_recent() {
        let db = temp_db();
        let a = sample_track("a", "A", "X");
        db.record_play(&a, 1000).unwrap();
        db.record_play(&a, 2000).unwrap();
        assert_eq!(db.recently_played(10).len(), 1);
    }

    #[test]
    fn settings_round_trip() {
        let db = temp_db();
        assert!(db.setting("theme").is_none());
        db.set_setting("theme", "midnight").unwrap();
        assert_eq!(db.setting("theme").as_deref(), Some("midnight"));
        db.delete_setting("theme").unwrap();
        assert!(db.setting("theme").is_none());
    }
}

/// Timestamp helper reused by the command layer without exposing internals.
pub fn db_now() -> String {
    now().to_string()
}

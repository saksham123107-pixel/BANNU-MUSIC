//! Application state + layout for the native Windows app.
//!
//! Everything here is plain Rust: a `View` enum for the three screens, a
//! `Hit` list rebuilt on every paint (so input hit-testing is exact for the
//! pixels that were drawn), and likes persisted to `library.json` beside the
//! .exe with the engine's own JSON helpers. Because painting goes through the
//! `Surface` trait, CI can exercise the real layout with no display.

use crate::audio::{self, Player, Song};
use crate::gdi::{self, rgb, POINT, COLORREF};
use crate::search::Index;
use banu_core::model::Track;
use banu_core::util::{self, json_escape};
use banu_core::Catalog;
use std::path::PathBuf;

/* ───────────── palette (matches the Android app) ───────────── */

pub const BG: COLORREF = rgb(10, 10, 12);
pub const SIDEBAR: COLORREF = rgb(17, 17, 20);
pub const CARD: COLORREF = rgb(28, 28, 34);
pub const CARD_HOT: COLORREF = rgb(38, 38, 47);
pub const TEXT: COLORREF = rgb(244, 244, 246);
pub const MUTED: COLORREF = rgb(160, 160, 172);
pub const DIM: COLORREF = rgb(110, 110, 122);
pub const ACCENT: COLORREF = rgb(139, 92, 246);
pub const ACCENT2: COLORREF = rgb(255, 92, 138);
pub const PINK: COLORREF = rgb(217, 70, 239);
pub const PLAYER_BG: COLORREF = rgb(16, 16, 20);
pub const TRACK_BG: COLORREF = rgb(40, 40, 48);

const SIDEBAR_W: i32 = 216;
const PLAYER_H: i32 = 84;
const PAD: i32 = 22;

/* ───────────── state ───────────── */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Search,
    Library,
}

/// What the app paints into: the real GDI canvas on Windows, a recorder in
/// tests and in `--selftest`. One paint path, so what CI checks is what ships.
pub trait Surface {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    fn fill(&mut self, color: u32);
    fn rect(&mut self, l: i32, t: i32, r: i32, b: i32, color: u32);
    fn round_rect(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, color: u32);
    fn round_rect_gradient(&mut self, l: i32, t: i32, r: i32, b: i32, radius: i32, top: u32, bottom: u32);
    fn circle(&mut self, cx: i32, cy: i32, radius: i32, color: u32);
    fn triangle(&mut self, p1: POINT, p2: POINT, p3: POINT, color: u32);
    fn bars(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32);
    fn text_width(&self, text: &str, size: i32, weight: i32) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: i32, y: i32, w: i32, h: i32, size: i32, weight: i32, color: u32, align: u32);
}

#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub track_ids: Vec<String>,
}

pub struct App {
    pub catalog: Catalog,
    pub view: View,
    pub query: String,
    pub rows: Vec<Row>,
    pub search_ids: Vec<String>,
    pub queue: Vec<String>,
    pub queue_index: usize,
    pub liked: Vec<String>,
    pub library_path: PathBuf,
    pub player: Player,
    pub hover: Option<usize>,
    pub hover_point: Option<(i32, i32)>,
    pub hits: Vec<Hit>,
    pub data_root: PathBuf,
    pub status: String,
    pub started_ms: u64,
    pub last_clicked: Option<String>,
}

#[derive(Clone)]
pub enum Action {
    View(View),
    Type(u32),
    Backspace,
    ClearSearch,
    PlayTrack { id: String, list: Vec<String>, index: usize },
    PlayList(Vec<String>),
    ShuffleAll,
    Next,
    Previous,
    TogglePlay,
    Seek(i32),
    Volume(i32),
    Like(String),
    OpenAlbum(String),
    SeekTo(f32),
}

pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub action: Action,
}

impl Hit {
    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

impl App {
    pub fn new(data_root: PathBuf) -> App {
        let catalog = build_catalog();
        let rows = build_rows(&catalog);
        let library_path = data_root.join("library.json");
        let mut app = App {
            catalog,
            view: View::Home,
            query: String::new(),
            rows,
            search_ids: Vec::new(),
            queue: Vec::new(),
            queue_index: 0,
            liked: Vec::new(),
            library_path,
            player: Player::new(),
            hover: None,
            hover_point: None,
            hits: Vec::new(),
            data_root,
            status: String::new(),
            started_ms: util::now_ms(),
            last_clicked: None,
        };
        app.load_library();
        app
    }

    /* ───────────── library persistence ───────────── */

    fn load_library(&mut self) {
        let Ok(raw) = std::fs::read_to_string(&self.library_path) else { return };
        let Some(json) = util::parse_json(&raw) else { return };
        if let Some(list) = json.get("liked") {
            self.liked = list
                .arr()
                .iter()
                .filter_map(|v| v.str().map(|s| s.to_string()))
                .collect();
        }
    }

    fn save_library(&self) {
        let list: Vec<String> = self
            .liked
            .iter()
            .map(|s| format!("\"{}\"", json_escape(s)))
            .collect();
        let body = format!("{{\"liked\":[{}]}}", list.join(","));
        if let Some(dir) = self.library_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.library_path, body);
    }

    pub fn is_liked(&self, id: &str) -> bool {
        self.liked.iter().any(|x| x == id)
    }

    /* ───────────── derived data ───────────── */

    pub fn now_playing(&self) -> Option<&Track> {
        self.queue
            .get(self.queue_index)
            .and_then(|id| self.catalog.track(id))
    }

    fn track(&self, id: &str) -> Option<&Track> {
        self.catalog.track(id)
    }

    fn row_of(&self, title: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.title == title)
    }

    /* ───────────── actions ───────────── */

    pub fn dispatch(&mut self, action: Action) {
        match action {
            Action::View(v) => {
                self.view = v;
                self.hover = None;
                if v == View::Search && self.query.is_empty() {
                    self.search_ids.clear();
                }
            }
            Action::Type(ch) => {
                if self.query.len() < 64 {
                    if let Some(c) = char::from_u32(ch) {
                        if !c.is_control() {
                            self.query.push(c);
                            self.run_search();
                        }
                    }
                }
            }
            Action::Backspace => {
                self.query.pop();
                self.run_search();
            }
            Action::ClearSearch => {
                self.query.clear();
                self.search_ids.clear();
            }
            Action::PlayTrack { id, list, index } => {
                self.queue = list;
                self.queue_index = index.min(self.queue.len().saturating_sub(1));
                self.start_current();
                let _ = id;
            }
            Action::PlayList(ids) => {
                if ids.is_empty() {
                    return;
                }
                self.queue = ids;
                self.queue_index = 0;
                self.start_current();
            }
            Action::ShuffleAll => {
                let mut ids: Vec<String> = self
                    .rows
                    .iter()
                    .flat_map(|r| r.track_ids.iter().cloned())
                    .collect();
                ids.sort_by_key(|id| {
                    let d = util::now_ms() / 3;
                    banu_core::catalog::fnv1a(&format!("{id}{d}"))
                });
                self.queue = ids;
                self.queue_index = 0;
                self.start_current();
            }
            Action::Next => self.next_track(),
            Action::Previous => self.previous_track(),
            Action::TogglePlay => self.toggle_play(),
            Action::Seek(pct) => self.seek_percent(pct),
            Action::Volume(pct) => self.player.set_volume(pct.clamp(0, 100) as u32),
            Action::Like(id) => self.toggle_like(&id),
            Action::OpenAlbum(id) => {
                // Jump to the album's first track (albums are one tap away).
                if let Some(album) = self.catalog.album(&id) {
                    let list = album.tracks.clone();
                    if !list.is_empty() {
                        self.queue = list;
                        self.queue_index = 0;
                        self.start_current();
                    }
                }
            }
            Action::SeekTo(pos) => self.seek_fraction(pos),
        }
    }

    fn run_search(&mut self) {
        let index = Index::new(&self.catalog);
        self.search_ids = index.query(&self.query, 60);
    }

    fn audio_path_for(&self, id: &str) -> Option<PathBuf> {
        let track = self.catalog.track(id)?;
        if let Some(audio) = track.audio.as_ref() {
            // Catalog paths look like "/media/demo/demo08.wav".
            let rel = audio.trim_start_matches('/');
            let p = self.data_root.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        // Fall back to the genre demo loop.
        let genre_demo = self.data_root.join("media/demo");
        let _ = genre_demo;
        let guess = self.data_root.join("media/demo/demo01.wav");
        if guess.is_file() {
            Some(guess)
        } else {
            None
        }
    }

    fn start_current(&mut self) {
        let Some(track) = self.now_playing() else { return };
        let id = track.id.clone();
        let title = track.title.clone();
        match self.audio_path_for(&id).and_then(|p| audio::load_wav(&p)) {
            Some(song) => {
                self.player.play_song(Song {
                    samples: song.samples,
                    rate: song.rate,
                });
                self.status = format!("Now playing · {title}");
            }
            None => {
                self.status = format!("No audio file for {title} (catalog only)");
            }
        }
        self.last_clicked = Some(id);
    }

    fn next_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.queue_index = (self.queue_index + 1) % self.queue.len();
        self.start_current();
    }

    fn previous_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.queue_index = if self.queue_index > 0 {
            self.queue_index - 1
        } else {
            self.queue.len() - 1
        };
        self.start_current();
    }

    fn toggle_play(&mut self) {
        if self.queue.is_empty() {
            // Nothing queued yet: start the first shelf.
            if let Some(row) = self.rows.first() {
                let ids = row.track_ids.clone();
                if !ids.is_empty() {
                    self.queue = ids;
                    self.queue_index = 0;
                    self.start_current();
                    return;
                }
            }
            return;
        }
        if self.player.is_playing() {
            self.player.pause();
        } else {
            self.player.resume();
        }
    }

    fn toggle_like(&mut self, id: &str) {
        if let Some(pos) = self.liked.iter().position(|x| x == id) {
            self.liked.remove(pos);
            self.status = "Removed from Liked Songs".into();
        } else {
            self.liked.insert(0, id.to_string());
            self.status = "Added to Liked Songs".into();
        }
        self.save_library();
    }

    fn seek_fraction(&mut self, fraction: f32) {
        let total = self.player.duration_ms();
        if total == 0 {
            return;
        }
        let target_ms = (total as f32 * fraction.clamp(0.0, 1.0)) as u64;
        self.player.seek_ms(target_ms);
    }

    fn seek_percent(&mut self, pct: i32) {
        self.seek_fraction(pct as f32 / 100.0);
    }

    pub fn tick(&mut self) {
        self.player.tick();
    }

    /* ───────────── input ───────────── */

    pub fn action_at(&self, x: i32, y: i32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.contains(x, y))
            .map(|h| h.action.clone())
    }

    /// Recompute which card the pointer is over; true if the picture changed.
    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        let new = self.hits.iter().position(|h| h.contains(x, y));
        let changed = new != self.hover || self.hover_point != Some((x, y));
        self.hover = new;
        self.hover_point = Some((x, y));
        changed
    }

    /// Cursor shape for a point: 0 = arrow, 1 = hand, 2 = resize (sliders).
    pub fn cursor_at(&self, x: i32, y: i32) -> u8 {
        let over_seek = self
            .hits
            .iter()
            .any(|h| h.contains(x, y) && matches!(h.action, Action::Seek(_) | Action::Volume(_)));
        if over_seek {
            return 2;
        }
        if self.hits.iter().any(|h| h.contains(x, y)) {
            return 1;
        }
        0
    }

    /* ───────────── painting ───────────── */

    pub fn paint<C: Surface>(&mut self, canvas: &mut C) {
        self.hits.clear();
        let w = canvas.width();
        let h = canvas.height();

        canvas.fill(BG);

        // ── sidebar ──
        canvas.rect(0, 0, SIDEBAR_W, h, SIDEBAR);
        self.paint_sidebar(canvas, w, h);

        // ── main area ──
        let mx = SIDEBAR_W;
        let mw = w - SIDEBAR_W;

        // top bar with search box
        canvas.text(
            "BANU",
            mx + PAD,
            18,
            120,
            30,
            22,
            gdi::FW_BLACK,
            TEXT,
            gdi::DT_LEFT,
        );
        canvas.text(
            "MUSIC",
            mx + PAD + 66,
            22,
            90,
            24,
            11,
            gdi::FW_BOLD,
            MUTED,
            gdi::DT_LEFT,
        );

        let box_x = mx + PAD + 200;
        let box_w = (mw - PAD * 2 - 200 - 140).max(220);
        self.paint_search_box(canvas, box_x, 14, box_w, 40);
        canvas.text(
            &self.status_label(),
            mx + mw - PAD - 132,
            20,
            132,
            28,
            11,
            gdi::FW_NORMAL,
            DIM,
            gdi::DT_RIGHT,
        );

        // Everything below the top bar.
        let y = 74;

        match self.view {
            View::Home => self.paint_home(canvas, mx, y, mw),
            View::Search => self.paint_search(canvas, mx, y, mw),
            View::Library => self.paint_library(canvas, mx, y, mw),
        }

        // ── player bar ──
        self.paint_player(canvas, w, h);
    }

    fn status_label(&self) -> String {
        let pos = self.player.position_ms();
        let dur = self.player.duration_ms();
        if dur == 0 {
            return "Ready".into();
        }
        format!("{} / {}", mmss(pos), mmss(dur))
    }

    fn paint_sidebar<C: Surface>(&mut self, canvas: &mut C, _w: i32, h: i32) {
        // logo tile
        canvas.round_rect_gradient(18, 20, 54, 56, 9, ACCENT, ACCENT2);
        let cx = 36;
        canvas.round_rect(cx - 9, 32, cx - 6, 44, 1, rgb(255, 255, 255));
        canvas.round_rect(cx - 2, 26, cx + 1, 50, 1, rgb(255, 255, 255));
        canvas.round_rect(cx + 5, 30, cx + 8, 46, 1, rgb(255, 255, 255));

        canvas.text("BANU", 64, 20, 100, 22, 15, gdi::FW_BLACK, TEXT, gdi::DT_LEFT);
        canvas.text("MUSIC", 64, 38, 100, 16, 9, gdi::FW_BOLD, MUTED, gdi::DT_LEFT);

        let nav = [
            ("Home", View::Home),
            ("Search", View::Search),
            ("Your Library", View::Library),
        ];
        let mut y = 84;
        for (label, view) in nav {
            let active = self.view == view;
            if active {
                canvas.round_rect(10, y, SIDEBAR_W - 10, y + 44, 10, rgb(32, 24, 48));
            }
            // simple icon: a rounded square / magnifier / bars
            match view {
                View::Home => {
                    canvas.circle(30, y + 22, 7, if active { ACCENT } else { MUTED });
                    canvas.circle(30, y + 22, 3, SIDEBAR);
                }
                View::Search => {
                    canvas.round_rect(22, y + 15, 36, y + 29, 7, if active { ACCENT } else { MUTED });
                    canvas.round_rect(24, y + 17, 34, y + 27, 6, SIDEBAR);
                    canvas.round_rect(35, y + 27, 40, y + 32, 2, if active { ACCENT } else { MUTED });
                }
                View::Library => {
                    let c = if active { ACCENT } else { MUTED };
                    canvas.round_rect(23, y + 14, 26, y + 30, 1, c);
                    canvas.round_rect(30, y + 14, 33, y + 30, 1, c);
                    canvas.round_rect(36, y + 16, 40, y + 30, 1, c);
                }
            }
            canvas.text(
                label,
                54,
                y + 12,
                SIDEBAR_W - 70,
                24,
                13,
                if active { gdi::FW_BOLD } else { gdi::FW_NORMAL },
                if active { TEXT } else { MUTED },
                gdi::DT_LEFT,
            );
            let action = Action::View(view);
            self.hits.push(Hit { x: 10, y, w: SIDEBAR_W - 20, h: 44, action });
            y += 48;
        }

        // ── liked songs shortcut ──
        y += 12;
        canvas.text("LIBRARY", 20, y, 140, 18, 9, gdi::FW_BOLD, DIM, gdi::DT_LEFT);
        y += 22;
        let liked_row = (y, self.liked.clone());
        canvas.round_rect(10, y, SIDEBAR_W - 10, y + 40, 9, CARD);
        canvas.round_rect_gradient(18, y + 6, 46, y + 34, 6, ACCENT, ACCENT2);
        canvas.text(
            "Liked Songs",
            56,
            y + 4,
            SIDEBAR_W - 76,
            20,
            12,
            gdi::FW_SEMIBOLD,
            TEXT,
            gdi::DT_LEFT,
        );
        canvas.text(
            &format!("{} songs", liked_row.1.len()),
            56,
            y + 20,
            SIDEBAR_W - 76,
            16,
            10,
            gdi::FW_NORMAL,
            MUTED,
            gdi::DT_LEFT,
        );
        if !liked_row.1.is_empty() {
            self.hits.push(Hit {
                x: 10,
                y,
                w: SIDEBAR_W - 20,
                h: 40,
                action: Action::PlayList(liked_row.1.clone()),
            });
        }
        y += 56;

        // ── queue preview ──
        canvas.text("UP NEXT", 20, y, 140, 18, 9, gdi::FW_BOLD, DIM, gdi::DT_LEFT);
        y += 22;
        let up_next: Vec<String> = self
            .queue
            .iter()
            .skip(self.queue_index + 1)
            .take(6)
            .cloned()
            .collect();
        if up_next.is_empty() {
            canvas.text("Play something to fill the queue", 20, y, SIDEBAR_W - 40, 20, 11, gdi::FW_NORMAL, DIM, gdi::DT_LEFT);
        }
        for (offset, id) in up_next.iter().enumerate() {
            if let Some(track) = self.catalog.track(id) {
                let ty = y + offset as i32 * 34;
                if ty + 34 > h - PLAYER_H - 10 {
                    break;
                }
                canvas.text(
                    &track.title,
                    24,
                    ty,
                    SIDEBAR_W - 60,
                    18,
                    11,
                    gdi::FW_NORMAL,
                    MUTED,
                    gdi::DT_LEFT,
                );
                canvas.text(
                    &track.artist,
                    24,
                    ty + 14,
                    SIDEBAR_W - 60,
                    16,
                    10,
                    gdi::FW_NORMAL,
                    DIM,
                    gdi::DT_LEFT,
                );
            }
        }
    }

    fn paint_search_box<C: Surface>(&mut self, canvas: &mut C, x: i32, y: i32, w: i32, h: i32) {
        canvas.round_rect(x, y, x + w, y + h, 20, CARD);
        // magnifier
        canvas.round_rect(x + 14, y + 12, x + 26, y + 24, 6, MUTED);
        canvas.round_rect(x + 16, y + 14, x + 24, y + 22, 5, CARD);
        canvas.round_rect(x + 25, y + 23, x + 30, y + 28, 2, MUTED);

        let hint = if self.view == View::Search {
            "Search songs, artists, genres…"
        } else {
            "Search — click here or press /"
        };
        let shown = if self.query.is_empty() {
            hint.to_string()
        } else {
            self.query.clone()
        };
        canvas.text(
            &shown,
            x + 36,
            y + 2,
            w - 50,
            h - 4,
            13,
            gdi::FW_NORMAL,
            if self.query.is_empty() { DIM } else { TEXT },
            gdi::DT_LEFT,
        );
        if !self.query.is_empty() {
            canvas.circle(x + w - 20, y + h / 2, 9, TRACK_BG);
            canvas.text("x", x + w - 27, y + h / 2 - 9, 16, 18, 12, gdi::FW_BOLD, TEXT, gdi::DT_CENTER);
            self.hits.push(Hit {
                x: x + w - 34,
                y: y + 8,
                w: 28,
                h: 24,
                action: Action::ClearSearch,
            });
        }
        self.hits.push(Hit { x, y, w, h, action: Action::View(View::Search) });
    }

    fn paint_home<C: Surface>(&mut self, canvas: &mut C, mx: i32, mut y: i32, mw: i32) {
        // hero
        let hero_h = 96;
        canvas.round_rect_gradient(mx + PAD, y, mx + mw - PAD, y + hero_h, 16, rgb(58, 32, 96), rgb(26, 18, 40));
        canvas.text(
            &format!("{} — {} songs, {} artists", greeting(), self.catalog.tracks.len(), self.catalog.artists.len()),
            mx + PAD + 22,
            y + 16,
            mw - PAD * 2 - 44,
            24,
            20,
            gdi::FW_BOLD,
            TEXT,
            gdi::DT_LEFT,
        );
        canvas.text(
            "Native Windows player · music plays in a few milliseconds",
            mx + PAD + 22,
            y + 44,
            mw - PAD * 2 - 44,
            20,
            12,
            gdi::FW_NORMAL,
            rgb(206, 196, 224),
            gdi::DT_LEFT,
        );

        // play all + shuffle buttons
        let btn_y = y + 64;
        canvas.round_rect(mx + PAD + 22, btn_y, mx + PAD + 132, btn_y + 26, 13, ACCENT);
        canvas.triangle(
            POINT { x: mx + PAD + 42, y: btn_y + 7 },
            POINT { x: mx + PAD + 42, y: btn_y + 19 },
            POINT { x: mx + PAD + 52, y: btn_y + 13 },
            rgb(255, 255, 255),
        );
        canvas.text("Play", mx + PAD + 56, btn_y, 60, 26, 12, gdi::FW_BOLD, rgb(255, 255, 255), gdi::DT_LEFT);
        let all: Vec<String> = self.rows.first().map(|r| r.track_ids.clone()).unwrap_or_default();
        self.hits.push(Hit {
            x: mx + PAD + 22,
            y: btn_y,
            w: 110,
            h: 26,
            action: Action::PlayList(all),
        });

        canvas.round_rect(mx + PAD + 142, btn_y, mx + PAD + 250, btn_y + 26, 13, TRACK_BG);
        canvas.text("Shuffle", mx + PAD + 156, btn_y, 90, 26, 12, gdi::FW_SEMIBOLD, TEXT, gdi::DT_LEFT);
        self.hits.push(Hit {
            x: mx + PAD + 142,
            y: btn_y,
            w: 108,
            h: 26,
            action: Action::ShuffleAll,
        });

        y += hero_h + 22;

        // shelves
        let mut shelf = 0;
        while y < canvas.height() - PLAYER_H {
            let Some(row) = self.rows.get(shelf).cloned() else { break };
            if y + 176 > canvas.height() - PLAYER_H {
                break;
            }
            self.paint_shelf(canvas, &row, mx + PAD, y, mw - PAD * 2);
            y += 190;
            shelf += 1;
        }
    }

    fn paint_shelf<C: Surface>(&mut self, canvas: &mut C, row: &Row, x: i32, y: i32, w: i32) {
        canvas.text(
            &row.title,
            x,
            y,
            400,
            22,
            15,
            gdi::FW_BOLD,
            TEXT,
            gdi::DT_LEFT,
        );
        let card_w = 128;
        let gap = 14;
        let cards = ((w + gap) / (card_w + gap)).max(1) as usize;
        for (i, id) in row.track_ids.iter().take(cards).enumerate() {
            let Some(track) = self.catalog.track(id) else { continue };
            let cx = x + i as i32 * (card_w + gap);
            let cy = y + 30;
            let hovered = match self.hover_point {
                Some((hx, hy)) => hx >= cx && hx < cx + card_w && hy >= cy && hy < cy + card_w + 46,
                None => false,
            };
            canvas.round_rect(cx, cy, cx + card_w, cy + card_w + 46, 12, if hovered { CARD_HOT } else { CARD });
            // cover: deterministic gradient + initials
            let hue_seed = banu_core::catalog::fnv1a(&track.id);
            let top = hue_color(hue_seed % 360, 0.78, 0.52);
            let bottom = hue_color((hue_seed + 48) % 360, 0.72, 0.28);
            canvas.round_rect_gradient(cx + 10, cy + 10, cx + card_w - 10, cy + card_w - 10, 9, top, bottom);
            let initials = initials(&track.title);
            canvas.text(
                &initials,
                cx + 10,
                cy + 10,
                card_w - 20,
                card_w - 20,
                30,
                gdi::FW_BLACK,
                rgb(255, 255, 255),
                gdi::DT_CENTER,
            );
            canvas.text(
                &track.title,
                cx + 10,
                cy + card_w + 2,
                card_w - 20,
                20,
                12,
                gdi::FW_SEMIBOLD,
                TEXT,
                gdi::DT_LEFT,
            );
            canvas.text(
                &track.artist,
                cx + 10,
                cy + card_w + 20,
                card_w - 20,
                18,
                10,
                gdi::FW_NORMAL,
                MUTED,
                gdi::DT_LEFT,
            );
            // play affordance on hover
            if hovered {
                canvas.circle(cx + card_w - 26, cy + card_w - 26, 15, ACCENT);
                canvas.triangle(
                    POINT { x: cx + card_w - 31, y: cy + card_w - 34 },
                    POINT { x: cx + card_w - 31, y: cy + card_w - 18 },
                    POINT { x: cx + card_w - 18, y: cy + card_w - 26 },
                    rgb(255, 255, 255),
                );
            }
            let index = row.track_ids.iter().position(|t| t == id).unwrap_or(0);
            self.hits.push(Hit {
                x: cx,
                y: cy,
                w: card_w,
                h: card_w + 46,
                action: Action::PlayTrack {
                    id: track.id.clone(),
                    list: row.track_ids.clone(),
                    index,
                },
            });
        }
    }

    fn paint_search<C: Surface>(&mut self, canvas: &mut C, mx: i32, y: i32, mw: i32) {
        if self.query.is_empty() {
            canvas.text("Browse", mx + PAD, y, 300, 24, 16, gdi::FW_BOLD, TEXT, gdi::DT_LEFT);
            let genres = self.catalog.genres();
            let tile_w = (mw - PAD * 2 - 24) / 4;
            let tile_h = 66;
            for (i, (name, count)) in genres.iter().enumerate().take(12) {
                let col = (i % 4) as i32;
                let rowi = (i / 4) as i32;
                let x = mx + PAD + col * (tile_w + 8);
                let ty = y + 34 + rowi * (tile_h + 8);
                let hue = banu_core::catalog::fnv1a(name) % 360;
                canvas.round_rect_gradient(
                    x,
                    ty,
                    x + tile_w,
                    ty + tile_h,
                    12,
                    hue_color(hue, 0.72, 0.45),
                    hue_color((hue + 40) % 360, 0.7, 0.24),
                );
                canvas.text(name, x + 12, ty + 10, tile_w - 24, 24, 14, gdi::FW_BOLD, rgb(255, 255, 255), gdi::DT_LEFT);
                canvas.text(
                    &format!("{} songs", count),
                    x + 12,
                    ty + 34,
                    tile_w - 24,
                    18,
                    10,
                    gdi::FW_NORMAL,
                    rgb(230, 226, 240),
                    gdi::DT_LEFT,
                );
                let genre = name.to_string();
                let ids: Vec<String> = self
                    .catalog
                    .tracks_by_genre(&genre, 100)
                    .into_iter()
                    .map(|t| t.id.clone())
                    .collect();
                self.hits.push(Hit {
                    x,
                    y: ty,
                    w: tile_w,
                    h: tile_h,
                    action: Action::PlayList(ids),
                });
            }
            return;
        }

        canvas.text(
            &format!("Results for \u{201c}{}\u{201d}", self.query),
            mx + PAD,
            y,
            mw - PAD * 2,
            24,
            15,
            gdi::FW_BOLD,
            TEXT,
            gdi::DT_LEFT,
        );
        if self.search_ids.is_empty() {
            canvas.text(
                "No matches. Try an artist, a mood or a genre.",
                mx + PAD,
                y + 34,
                mw - PAD * 2,
                24,
                13,
                gdi::FW_NORMAL,
                MUTED,
                gdi::DT_LEFT,
            );
            return;
        }
        let list = self.search_ids.clone();
        // One take/put for the whole list instead of per row.
        let mut hits = std::mem::take(&mut self.hits);
        let mut ty = y + 34;
        for (i, id) in list.iter().enumerate() {
            if ty + 56 > canvas.height() - PLAYER_H {
                break;
            }
            // Clone one small record so `&mut self` is free while painting.
            let Some(track) = self.catalog.track(id).cloned() else { continue };
            self.draw_track_row(canvas, &mut hits, &track, i, ty, mx + PAD, mw - PAD * 2, &list);
            ty += 58;
        }
        self.hits = hits;
    }

    fn draw_track_row<C: Surface>(
        &self,
        canvas: &mut C,
        hits: &mut Vec<Hit>,
        track: &Track,
        index: usize,
        y: i32,
        x: i32,
        w: i32,
        list: &[String],
    ) {
        let hovered = match self.hover_point {
            Some((_, hy)) => hy >= y && hy < y + 52,
            None => false,
        };
        canvas.round_rect(x, y, x + w, y + 52, 9, if hovered { CARD_HOT } else { CARD });
        let hue = banu_core::catalog::fnv1a(&track.id) % 360;
        canvas.round_rect_gradient(x + 8, y + 6, x + 48, y + 46, 7, hue_color(hue, 0.78, 0.5), hue_color((hue + 48) % 360, 0.7, 0.26));
        canvas.text(
            &initials(&track.title),
            x + 8,
            y + 6,
            40,
            40,
            14,
            gdi::FW_BLACK,
            rgb(255, 255, 255),
            gdi::DT_CENTER,
        );
        canvas.text(&track.title, x + 60, y + 8, w - 300, 20, 13, gdi::FW_SEMIBOLD, TEXT, gdi::DT_LEFT);
        canvas.text(
            &format!("{} · {}", track.artist, track.album),
            x + 60,
            y + 27,
            w - 300,
            18,
            11,
            gdi::FW_NORMAL,
            MUTED,
            gdi::DT_LEFT,
        );
        canvas.text(
            &mmss(track.duration_ms as u64),
            x + w - 210,
            y + 16,
            50,
            20,
            11,
            gdi::FW_NORMAL,
            DIM,
            gdi::DT_RIGHT,
        );

        // like button
        let liked = self.is_liked(&track.id);
        let lx = x + w - 140;
        canvas.circle(lx + 16, y + 26, 15, if liked { rgb(58, 26, 40) } else { TRACK_BG });
        canvas.text(
            if liked { "\u{2665}" } else { "\u{2661}" },
            lx + 3,
            y + 12,
            28,
            28,
            15,
            gdi::FW_BOLD,
            if liked { ACCENT2 } else { MUTED },
            gdi::DT_CENTER,
        );
        hits.push(Hit {
            x: lx,
            y: y + 10,
            w: 32,
            h: 32,
            action: Action::Like(track.id.clone()),
        });

        // play this row
        let px = x + w - 60;
        canvas.circle(px + 16, y + 26, 15, ACCENT);
        canvas.triangle(
            POINT { x: px + 12, y: y + 19 },
            POINT { x: px + 12, y: y + 33 },
            POINT { x: px + 24, y: y + 26 },
            rgb(255, 255, 255),
        );
        hits.push(Hit {
            x: px,
            y: y + 10,
            w: 32,
            h: 32,
            action: Action::PlayTrack {
                id: track.id.clone(),
                list: list.to_vec(),
                index,
            },
        });

        // whole row plays too
        hits.push(Hit {
            x,
            y,
            w: w - 160,
            h: 52,
            action: Action::PlayTrack {
                id: track.id.clone(),
                list: list.to_vec(),
                index,
            },
        });
    }

    fn paint_library<C: Surface>(&mut self, canvas: &mut C, mx: i32, y: i32, mw: i32) {
        canvas.text("Your Library", mx + PAD, y, 400, 26, 20, gdi::FW_BOLD, TEXT, gdi::DT_LEFT);
        canvas.text(
            &format!("{} liked songs · {} in rotation", self.liked.len(), self.queue.len()),
            mx + PAD,
            y + 28,
            mw - PAD * 2,
            20,
            11,
            gdi::FW_NORMAL,
            MUTED,
            gdi::DT_LEFT,
        );

        let mut ty = y + 58;
        if self.liked.is_empty() {
            canvas.text(
                "Tap the heart on any song to save it here.",
                mx + PAD,
                ty,
                mw - PAD * 2,
                24,
                13,
                gdi::FW_NORMAL,
                MUTED,
                gdi::DT_LEFT,
            );
            return;
        }

        canvas.round_rect(mx + PAD, ty, mx + PAD + 120, ty + 26, 13, ACCENT);
        canvas.text("Play liked", mx + PAD + 12, ty, 110, 26, 12, gdi::FW_BOLD, rgb(255, 255, 255), gdi::DT_LEFT);
        self.hits.push(Hit {
            x: mx + PAD,
            y: ty,
            w: 120,
            h: 26,
            action: Action::PlayList(self.liked.clone()),
        });
        ty += 40;

        let list = self.liked.clone();
        let mut hits = std::mem::take(&mut self.hits);
        for (i, id) in list.iter().enumerate() {
            if ty + 56 > canvas.height() - PLAYER_H {
                break;
            }
            let Some(track) = self.catalog.track(id).cloned() else { continue };
            self.draw_track_row(canvas, &mut hits, &track, i, ty, mx + PAD, mw - PAD * 2, &list);
            ty += 58;
        }
        self.hits = hits;
    }

    fn paint_player<C: Surface>(&mut self, canvas: &mut C, w: i32, h: i32) {
        let top = h - PLAYER_H;
        canvas.rect(0, top, w, h, PLAYER_BG);
        canvas.rect(0, top, w, top + 1, rgb(36, 36, 44));

        let now = self.now_playing().cloned();
        let (title, artist, album_id, hue) = match now.as_ref() {
            Some(t) => (
                t.title.clone(),
                t.artist.clone(),
                t.album_id.clone(),
                banu_core::catalog::fnv1a(&t.id) % 360,
            ),
            None => ("Nothing playing".to_string(), "Pick a song to start".to_string(), String::new(), 260),
        };

        // artwork
        canvas.round_rect_gradient(20, top + 14, 76, top + 70, 8, hue_color(hue, 0.8, 0.52), hue_color((hue + 48) % 360, 0.72, 0.26));
        canvas.text(&initials(&title), 20, top + 14, 56, 56, 20, gdi::FW_BLACK, rgb(255, 255, 255), gdi::DT_CENTER);

        canvas.text(&title, 90, top + 16, 260, 22, 13, gdi::FW_SEMIBOLD, TEXT, gdi::DT_LEFT);
        canvas.text(&artist, 90, top + 36, 260, 18, 11, gdi::FW_NORMAL, MUTED, gdi::DT_LEFT);

        // like
        let liked = now.as_ref().map(|t| self.is_liked(&t.id)).unwrap_or(false);
        canvas.circle(300, top + 42, 15, if liked { rgb(58, 26, 40) } else { TRACK_BG });
        canvas.text(
            if liked { "\u{2665}" } else { "\u{2661}" },
            287,
            top + 28,
            28,
            28,
            15,
            gdi::FW_BOLD,
            if liked { ACCENT2 } else { MUTED },
            gdi::DT_CENTER,
        );
        if let Some(t) = now.as_ref() {
            self.hits.push(Hit {
                x: 284,
                y: top + 26,
                w: 32,
                h: 32,
                action: Action::Like(t.id.clone()),
            });
        }

        // transport
        let cx = w / 2;
        let cy = top + 34;
        // previous
        canvas.round_rect(cx - 120, cy - 6, cx - 108, cy + 6, 1, MUTED);
        canvas.triangle(POINT { x: cx - 96, y: cy - 8 }, POINT { x: cx - 96, y: cy + 8 }, POINT { x: cx - 108, y: cy }, MUTED);
        self.hits.push(Hit { x: cx - 128, y: cy - 16, w: 40, h: 32, action: Action::Previous });
        // play/pause
        let playing = self.player.is_playing();
        canvas.circle(cx, cy, 20, rgb(255, 255, 255));
        if playing {
            canvas.bars(cx - 6, cy - 8, 13, 16, BG);
        } else {
            canvas.triangle(POINT { x: cx - 5, y: cy - 8 }, POINT { x: cx - 5, y: cy + 8 }, POINT { x: cx + 8, y: cy }, BG);
        }
        self.hits.push(Hit { x: cx - 22, y: cy - 22, w: 44, h: 44, action: Action::TogglePlay });
        // next
        canvas.triangle(POINT { x: cx + 96, y: cy - 8 }, POINT { x: cx + 96, y: cy + 8 }, POINT { x: cx + 108, y: cy }, MUTED);
        canvas.round_rect(cx + 108, cy - 6, cx + 120, cy + 6, 1, MUTED);
        self.hits.push(Hit { x: cx + 88, y: cy - 16, w: 40, h: 32, action: Action::Next });

        // seek bar
        let dur = self.player.duration_ms().max(1);
        let pos = self.player.position_ms().min(dur);
        let frac = pos as f32 / dur as f32;
        let bar_y = top + 62;
        let bx = cx - 220;
        let bw = 440;
        canvas.text(&mmss(pos), bx - 46, bar_y - 8, 42, 16, 10, gdi::FW_NORMAL, DIM, gdi::DT_RIGHT);
        canvas.round_rect(bx, bar_y, bx + bw, bar_y + 5, 2, TRACK_BG);
        let filled = (bw as f32 * frac) as i32;
        if filled > 0 {
            canvas.round_rect_gradient(bx, bar_y, bx + filled, bar_y + 5, 2, ACCENT, PINK);
            canvas.circle(bx + filled, bar_y + 2, 5, rgb(255, 255, 255));
        }
        for pct in 0..=100 {
            if pct % 5 != 0 {
                continue;
            }
            let x = bx + (bw as f32 * pct as f32 / 100.0) as i32;
            self.hits.push(Hit { x: x - 6, y: bar_y - 10, w: 12, h: 25, action: Action::Seek(pct) });
        }
        canvas.text(&mmss(dur), bx + bw + 6, bar_y - 8, 42, 16, 10, gdi::FW_NORMAL, DIM, gdi::DT_LEFT);

        // volume
        canvas.text("\u{266A}", w - 210, top + 20, 20, 20, 14, gdi::FW_BOLD, MUTED, gdi::DT_LEFT);
        let vx = w - 184;
        let vw = 120;
        canvas.round_rect(vx, top + 30, vx + vw, top + 34, 2, TRACK_BG);
        canvas.round_rect(vx, top + 30, vx + (vw * 8) / 10, top + 34, 2, MUTED);
        for pct in 0..=10 {
            let x = vx + (vw * pct) / 10;
            self.hits.push(Hit { x: x - 6, y: top + 20, w: 12, h: 24, action: Action::Volume(pct * 10) });
        }
        let _ = &album_id;
    }
}

/* ───────────── helpers ───────────── */

pub fn mmss(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn initials(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace().take(2) {
        if let Some(c) = word.chars().next() {
            out.extend(c.to_uppercase());
        }
    }
    if out.is_empty() {
        "?".into()
    } else {
        out
    }
}

fn hue_color(hue: u32, sat: f32, val: f32) -> COLORREF {
    let h = (hue % 360) as f32 / 60.0;
    let c = val * sat;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = val - c;
    let to = |v: f32| ((v + m) * 255.0).clamp(0.0, 255.0) as u8;
    rgb(to(r1), to(g1), to(b1))
}

fn greeting() -> &'static str {
    let hours = (util::now_ms() / 3_600_000) % 24;
    match hours {
        4..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=20 => "Good evening",
        _ => "Good night",
    }
}

/* ───────────── catalog + shelves ───────────── */

pub fn build_catalog() -> Catalog {
    use banu_core::model::{Album, Artist};
    let raw = include_str!("../../../data/catalog.json");
    let j = util::parse_json(raw).unwrap_or(util::Json::Null);
    let s = |j: &util::Json, k: &str| j.get(k).and_then(|v| v.str()).unwrap_or("").to_string();
    let n = |j: &util::Json, k: &str| j.get(k).and_then(|v| v.u64()).unwrap_or(0);

    // genre -> bundled demo loop, from the catalog's own map
    let mut genre_demo: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Some(map) = j.get("genreDemo") {
        for (genre, path) in map.obj().iter() {
            if let Some(p) = path.str() {
                genre_demo.insert(genre.clone(), p.to_string());
            }
        }
    }
    let demo_fallback = || "/media/demo/demo01.wav".to_string();

    let mut artists = Vec::new();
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
                        .filter_map(|v| v.str().map(|x| x.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    let mut albums = Vec::new();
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
                        .filter_map(|v| v.str().map(|x| x.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    let mut tracks = Vec::new();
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
            // Every track is audible: its licensed stream if the catalog has
            // one, otherwise the generated demo loop for its genre.
            audio: Some(
                t.get("audio")
                    .and_then(|v| v.str())
                    .map(|x| x.to_string())
                    .or_else(|| genre_demo.get(&s(t, "genre")).cloned())
                    .unwrap_or_else(demo_fallback),
            ),
        });
    }
    Catalog::build(tracks, albums, artists)
}

fn build_rows(catalog: &Catalog) -> Vec<Row> {
    let mut rows = Vec::new();
    let top = |limit: usize| -> Vec<String> {
        catalog.top_tracks(limit).into_iter().map(|t| t.id.clone()).collect()
    };
    rows.push(Row { title: "Made for you".into(), track_ids: top(14) });
    rows.push(Row {
        title: "Bollywood hits".into(),
        track_ids: catalog.tracks_by_genre("Bollywood", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows.push(Row {
        title: "Punjabi pop".into(),
        track_ids: catalog.tracks_by_genre("Punjabi Pop", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows.push(Row {
        title: "Lo-Fi study".into(),
        track_ids: catalog.tracks_by_genre("Lo-Fi", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows.push(Row {
        title: "EDM drops".into(),
        track_ids: catalog.tracks_by_genre("EDM", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows.push(Row {
        title: "Tamil melodies".into(),
        track_ids: catalog.tracks_by_genre("Tamil Melody", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows.push(Row {
        title: "Late night R&B".into(),
        track_ids: catalog.tracks_by_genre("R&B", 14).into_iter().map(|t| t.id.clone()).collect(),
    });
    rows
}


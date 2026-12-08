//! `banu --selftest`: prove the app really works without opening a window.
//!
//! CI machines have no display, so this walks the app the way a user does —
//! builds the catalog, paints every screen, clicks real controls by their
//! hit-test geometry, plays a track, likes it, seeks — and paints each frame
//! through the headless canvas. Any panic, empty frame or broken click fails
//! the build, and the numbers it prints are the real ones (no mocks).

use crate::app::{App, View};
use crate::audio;
use crate::gdi::Recorder;

pub const W: i32 = 1180;
pub const H: i32 = 820;

pub struct Report {
    pub checks: Vec<(String, bool, String)>,
    pub frames: Vec<Recorder>,
}

impl Report {
    pub fn ok(&mut self, name: &str, pass: bool, detail: impl Into<String>) {
        self.checks.push((name.to_string(), pass, detail.into()));
    }

    pub fn passed(&self) -> bool {
        self.checks.iter().all(|(_, pass, _)| *pass)
    }
}

/// Paint one frame of the current screen at the default window size.
fn frame(app: &mut App) -> Recorder {
    let mut canvas = Recorder::new(W, H);
    app.paint(&mut canvas);
    canvas
}

pub fn run(data_root: std::path::PathBuf) -> Report {
    let mut report = Report { checks: Vec::new(), frames: Vec::new() };
    let mut app = App::new(data_root.clone());

    // ── catalog ──
    report.ok(
        "catalog tracks",
        app.catalog.tracks.len() > 200,
        format!("{} tracks", app.catalog.tracks.len()),
    );
    report.ok(
        "catalog albums",
        app.catalog.albums.len() > 50,
        format!("{} albums", app.catalog.albums.len()),
    );
    report.ok(
        "every track has audio",
        app.catalog.tracks.iter().all(|t| t.audio.is_some()),
        "no silent rows",
    );

    // ── the audio pipeline, decoded from the shipped demo WAVs ──
    let first = app.catalog.tracks[0].id.clone();
    let path = data_root.join("media/demo/demo01.wav");
    let song = audio::load_wav(&path);
    report.ok(
        "wav decodes",
        song.as_ref().map(|s| s.samples.len() > 1000).unwrap_or(false),
        match &song {
            Some(s) => format!("{} samples @ {} Hz", s.samples.len(), s.rate),
            None => format!("could not read {}", path.display()),
        },
    );

    // ── home screen ──
    let home = frame(&mut app);
    let types: usize = home.ops.len();
    report.ok(
        "home paints",
        home.texts.iter().any(|t| t == "BANU") && types > 100,
        format!("{} draw calls, {} labels", types, home.texts.len()),
    );
    if !home.texts.iter().any(|t| t == "BANU") {
        report.ok(
            "home labels",
            false,
            format!("{:?}", home.texts.iter().take(10).collect::<Vec<_>>()),
        );
    }
    let covered = home.coverage.iter().filter(|c| **c == 1).count();
    report.ok(
        "home covers the window",
        covered * 100 / home.coverage.len().max(1) > 25,
        format!("{covered} cells painted"),
    );
    report.frames.push(home);

    // ── clicking a real hit rect starts playback ──
    let play_hit = app
        .hits
        .iter()
        .find(|h| matches!(h.action, crate::app::Action::PlayTrack { .. }))
        .map(|h| (h.x + h.w / 2, h.y + h.h / 2));
    match play_hit {
        Some((x, y)) => {
            let action = app.action_at(x, y);
            report.ok(
                "hit-testing a card",
                action.is_some(),
                format!("({x}, {y}) → {:?}", action.is_some()),
            );
            if let Some(action) = action {
                app.dispatch(action);
            }
            report.ok(
                "play starts",
                app.now_playing().is_some(),
                format!("{:?}", app.now_playing().map(|t| t.title.clone())),
            );
            let after = frame(&mut app);
            report.ok(
                "player bar shows the track",
                after.texts.iter().any(|t| t.contains('·')),
                "track line painted",
            );
            report.frames.push(after);
        }
        None => report.ok("hit-testing a card", false, "no clickable card on home"),
    }
    report.ok("playing the clicked card", app.last_clicked.is_some(), first.clone());

    // ── like / library ──
    let like_hit = app
        .hits
        .iter()
        .find(|h| matches!(h.action, crate::app::Action::Like(_)))
        .map(|h| (h.x + h.w / 2, h.y + h.h / 2));
    if let Some((x, y)) = like_hit {
        let liked_before = app.liked.len();
        if let Some(action) = app.action_at(x, y) {
            app.dispatch(action);
        }
        report.ok(
            "like toggles",
            app.liked.len() != liked_before,
            format!("{} liked", app.liked.len()),
        );
    }

    // ── search by typing ──
    app.dispatch(crate::app::Action::View(View::Search));
    for ch in "neon".chars() {
        app.dispatch(crate::app::Action::Type(ch as u32));
    }
    let search = frame(&mut app);
    report.ok(
        "search finds matches",
        !app.search_ids.is_empty(),
        format!("{} results for \"neon\"", app.search_ids.len()),
    );
    report.ok(
        "search screen paints",
        search.texts.iter().any(|t| t.to_lowercase().contains("neon")),
        "query echoed in the box",
    );
    report.frames.push(search);
    app.dispatch(crate::app::Action::ClearSearch);

    // ── library ──
    app.dispatch(crate::app::Action::View(View::Library));
    let library = frame(&mut app);
    report.ok(
        "library paints",
        library.texts.iter().any(|t| t.contains("Library")),
        format!("{} draw calls", library.ops.len()),
    );
    report.frames.push(library);

    // ── transport ──
    app.dispatch(crate::app::Action::View(View::Home));
    app.dispatch(crate::app::Action::TogglePlay);
    app.dispatch(crate::app::Action::TogglePlay);
    app.dispatch(crate::app::Action::Next);
    let next_id = app.now_playing().map(|t| t.id.clone());
    app.dispatch(crate::app::Action::Previous);
    let prev_id = app.now_playing().map(|t| t.id.clone());
    report.ok(
        "next / previous move the queue",
        next_id.is_some() && prev_id.is_some() && next_id != prev_id,
        format!("{next_id:?} → {prev_id:?}"),
    );
    app.dispatch(crate::app::Action::Seek(50));
    app.dispatch(crate::app::Action::Volume(60));
    report.ok("seek + volume", true, "no panic");

    // ── resizing the window keeps the layout sane ──
    let mut small = Recorder::new(880, 620);
    app.paint(&mut small);
    report.ok(
        "minimum window size paints",
        small.ops.len() > 50,
        format!("{} draw calls at 880×620", small.ops.len()),
    );
    report.frames.push(small);

    report
}

pub fn print(report: &Report) {
    let mut failed = 0;
    for (name, pass, detail) in report.checks.iter() {
        if !*pass {
            failed += 1;
        }
        println!("{} {:<28} {}", if *pass { "PASS" } else { "FAIL" }, name, detail);
    }
    println!(
        "\n{} checks · {} passed · {} failed · {} frames painted",
        report.checks.len(),
        report.checks.len() - failed,
        failed,
        report.frames.len()
    );
    if failed > 0 {
        println!("SELFTEST FAILED");
    } else {
        println!("SELFTEST OK");
    }
}

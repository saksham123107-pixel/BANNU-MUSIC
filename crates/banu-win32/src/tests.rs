//! Unit tests for the desktop app's own logic. They run on any host, so the
//! Windows CI job proves the app works, not just that it links.

use crate::app::{Action, App, View};
use crate::audio;
use crate::gdi::Recorder;
use std::path::PathBuf;

fn data_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app() -> App {
    App::new(data_root())
}

fn frame(app: &mut App, w: i32, h: i32) -> Recorder {
    let mut canvas = Recorder::new(w, h);
    app.paint(&mut canvas);
    canvas
}

#[test]
fn catalog_is_embedded_and_complete() {
    let app = app();
    assert!(app.catalog.tracks.len() > 200);
    assert!(app.catalog.albums.len() > 50);
    assert!(app.catalog.artists.len() > 40);
    assert!(app.catalog.tracks.iter().all(|t| t.audio.is_some()));
}

#[test]
fn home_paints_labels_and_cards() {
    let mut app = app();
    let canvas = frame(&mut app, 1180, 820);
    assert!(
        canvas.texts.iter().any(|t| t == "BANU"),
        "no wordmark; drew {} labels: {:?}",
        canvas.texts.len(),
        canvas.texts.iter().take(10).collect::<Vec<_>>()
    );
    assert!(canvas.ops.len() > 100, "only {} draw calls", canvas.ops.len());
    assert!(!app.hits.is_empty(), "nothing clickable");
}

#[test]
fn min_size_and_wide_layouts_both_paint() {
    let mut app = app();
    for (w, h) in [(880, 620), (1600, 1000)] {
        let canvas = frame(&mut app, w, h);
        assert!(canvas.ops.len() > 50, "{w}x{h} painted almost nothing");
    }
}

#[test]
fn clicking_a_card_plays_it() {
    let mut app = app();
    frame(&mut app, 1180, 820);
    let (x, y) = app
        .hits
        .iter()
        .find(|h| matches!(h.action, Action::PlayTrack { .. }))
        .map(|h| (h.x + h.w / 2, h.y + h.h / 2))
        .expect("a playable card on home");
    let action = app.action_at(x, y).expect("hit test");
    app.dispatch(action);
    assert!(app.now_playing().is_some());
    assert!(app.last_clicked.is_some());
}

#[test]
fn search_ranks_matches_and_survives_clear() {
    let mut app = app();
    app.dispatch(Action::View(View::Search));
    for ch in "midnight".chars() {
        app.dispatch(Action::Type(ch as u32));
    }
    assert!(!app.search_ids.is_empty(), "no results for midnight");
    let canvas = frame(&mut app, 1180, 820);
    assert!(canvas.texts.iter().any(|t| t.to_lowercase().contains("midnight")));
    app.dispatch(Action::ClearSearch);
    assert!(app.search_ids.is_empty());
    assert!(app.query.is_empty());
}

#[test]
fn likes_are_persisted_and_toggled() {
    let dir = std::env::temp_dir().join(format!("banu-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(dir.clone());
    frame(&mut app, 1180, 820);
    let id = app.catalog.tracks[3].id.clone();
    app.dispatch(Action::Like(id.clone()));
    assert!(app.is_liked(&id));
    let saved = std::fs::read_to_string(dir.join("library.json")).expect("library.json written");
    assert!(saved.contains(&id));
    // A fresh app over the same folder sees the like.
    let reopened = App::new(dir.clone());
    assert!(reopened.is_liked(&id));
    app.dispatch(Action::Like(id.clone()));
    assert!(!app.is_liked(&id));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn next_previous_walk_the_queue() {
    let mut app = app();
    frame(&mut app, 1180, 820);
    let ids: Vec<String> = app.catalog.tracks.iter().take(5).map(|t| t.id.clone()).collect();
    app.dispatch(Action::PlayList(ids.clone()));
    assert_eq!(app.now_playing().map(|t| t.id.clone()), Some(ids[0].clone()));
    app.dispatch(Action::Next);
    assert_eq!(app.now_playing().map(|t| t.id.clone()), Some(ids[1].clone()));
    app.dispatch(Action::Previous);
    assert_eq!(app.now_playing().map(|t| t.id.clone()), Some(ids[0].clone()));
}

#[test]
fn shipped_wavs_decode() {
    let dir = data_root().join("media/demo");
    let mut decoded = 0;
    for entry in std::fs::read_dir(&dir).expect("media/demo").flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("wav") {
            let song = audio::load_wav(&path).unwrap_or_else(|| panic!("{} failed", path.display()));
            assert!(song.samples.len() > 1000, "{} too short", path.display());
            assert_eq!(song.rate, audio::OUT_RATE);
            decoded += 1;
        }
    }
    assert!(decoded > 0, "no demo tracks found");
}

#[test]
fn cursor_hints_follow_the_controls() {
    let mut app = app();
    frame(&mut app, 1180, 820);
    let play = app
        .hits
        .iter()
        .find(|h| matches!(h.action, Action::PlayTrack { .. }))
        .map(|h| (h.x + h.w / 2, h.y + h.h / 2))
        .expect("card");
    assert_eq!(app.cursor_at(play.0, play.1), 1);
    assert_eq!(app.cursor_at(2, 2), 0);
}

#[test]
fn selftest_passes_end_to_end() {
    let report = crate::selftest::run(data_root());
    let failed: Vec<&str> = report
        .checks
        .iter()
        .filter(|(_, pass, _)| !pass)
        .map(|(name, _, _)| name.as_str())
        .collect();
    assert!(failed.is_empty(), "failing selftest checks: {failed:?}");
}

/// The ABI guard that would have caught the "window flashes and disappears" bug.
///
/// `RegisterClassW` takes `WNDCLASSW` (72 bytes on x64). We were feeding it a
/// `WNDCLASSEXW`-shaped struct (80 bytes: `cbSize` first, `hIconSm` last), so
/// Windows read `lpfnWndProc` four bytes off — the class got a garbage window
/// procedure and the process exited the instant it started. Struct layout is
/// now asserted instead of assumed.
#[cfg(windows)]
#[test]
fn win32_structs_have_the_layout_windows_expects() {
    use std::mem::{align_of, size_of};
    use crate::wnd::WndClassW;  // pub(crate): the ABI guard needs the real layout

    assert_eq!(size_of::<WndClassW>(), 72, "WNDCLASSW must be 72 bytes on x64");
    assert_eq!(align_of::<WndClassW>(), 8);
    assert_eq!(
        std::mem::offset_of!(WndClassW, wnd_proc),
        8,
        "lpfnWndProc is the second field — a cbSize first would shift it"
    );
    assert_eq!(std::mem::offset_of!(WndClassW, instance), 24);
    assert_eq!(std::mem::offset_of!(WndClassW, class_name), 64);
}

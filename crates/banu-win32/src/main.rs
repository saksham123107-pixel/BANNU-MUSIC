//! # BANU MUSIC — Windows app
//!
//! A real desktop application: its own Win32 window, its own GDI renderer and
//! its own audio output (WinMM). **No browser, no webview, no HTTP server** —
//! the catalog, the search index and the library are compiled straight into the
//! .exe, so clicking a card reaches the speakers in about a tenth of a second.
//!
//! `banu --selftest` runs the whole app headlessly (CI uses it): it builds the
//! catalog, paints every screen, clicks real controls, decodes a song and
//! prints a pass/fail report.

// Win32 interop names (HDC, HWND, ...), the wide GDI surface and a few
// deliberately-exported helpers do not fit clippy's style lints; everything
// else in this crate is linted normally by `cargo clippy --workspace`.
#![allow(
    clippy::upper_case_acronyms,
    clippy::too_many_arguments,
    clippy::vec_box,
    clippy::type_complexity,
    clippy::manual_is_multiple_of,
    clippy::needless_range_loop,
    dead_code
)]
#![allow(non_snake_case)]

mod app;
mod audio;
mod gdi;
mod search;
mod selftest;

#[cfg(test)]
mod tests;

#[cfg(windows)]
mod wnd;

fn data_root() -> std::path::PathBuf {
    // Next to the .exe when the data ships with it (the release zip does that),
    // otherwise the repo root during development.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("data/catalog.json").is_file() {
                return dir.to_path_buf();
            }
        }
    }
    if let Ok(root) = std::env::var("BANU_ROOT") {
        return std::path::PathBuf::from(root);
    }
    std::path::PathBuf::from(".")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = data_root();

    if args.iter().any(|a| a == "--selftest") {
        let report = selftest::run(root);
        selftest::print(&report);
        std::process::exit(if report.passed() { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("BANU MUSIC {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    #[cfg(windows)]
    {
        if let Err(code) = wnd::run(root) {
            // No console when it is double-clicked: say it in a window.
            let msg = format!(
                "BANU MUSIC could not open its window (Windows error {code}).\n\n\
                 Error 1 = the window class was rejected, 2 = the window was not \
                 created. Please report this code."
            );
            eprintln!("{msg}");
            wnd::fatal(&msg);
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!(
            "BANU MUSIC is a Windows application — run it on Windows.\n\
             On this machine you can still exercise the app headlessly:\n  \
             cargo run -p banu-win32 -- --selftest"
        );
        std::process::exit(2);
    }
}

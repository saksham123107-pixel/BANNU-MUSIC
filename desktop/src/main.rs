//! BANU MUSIC — PC desktop shell (Rust + Tauri).
//!
//! The desktop app is intentionally thin: Tauri hosts the same `/web` UI in a
//! native window (≈10 MB binary, native WebView, hardware video/audio decode)
//! and starts the Rust engine in-process. That gives you a real desktop app
//! with no Electron-style memory cost.
//!
//! Build (needs Rust + Tauri CLI; the Tauri crates are fetched from crates.io,
//! which is why this crate is NOT part of the offline workspace):
//!
//! ```bash
//! cargo install tauri-cli --version "^2"
//! cd desktop && cargo tauri dev     # dev window against the local server
//! cd desktop && cargo tauri build   # .msi / .dmg / .AppImage
//! ```
//!
//! For a dependency-free native window instead, see `docs/native-window.md`.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    // 1. Pick a free port so the desktop app never clashes with a dev server.
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .unwrap_or(8080);

    // 2. Content root: the installed app bundle, or the repo during dev.
    let root = std::env::var("BANU_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));

    // 3. Boot the engine on a worker thread (same crate as the server binary).
    let r = root.clone();
    std::thread::spawn(move || {
        let listener = match TcpListener::bind(format!("127.0.0.1:{port}")) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("engine bind failed: {e}");
                return;
            }
        };
        let app = banu_server_app::App::new(r);
        let handler: banu_core::http::Handler = Arc::new(move |req| app.handle(req));
        let _ = banu_core::http::serve_on(listener, handler);
    });

    // 4. Open the player window.
    let url = format!("http://127.0.0.1:{port}/web/");
    println!("BANU MUSIC desktop → {url}");

    tauri::Builder::default()
        .setup(move |app| {
            use tauri::Manager;
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::External(url.parse().expect("valid url")),
            )
            .title("BANU MUSIC")
            .inner_size(1280.0, 800.0)
            .min_inner_size(380.0, 600.0)
            .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running BANU MUSIC");
}

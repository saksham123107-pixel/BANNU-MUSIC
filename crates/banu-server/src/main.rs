//! BANU MUSIC — server entry point.
//!
//! Usage:
//!   banu-server [--port 8080] [--host 0.0.0.0] [--root .] [--threads N]
//!
//! The HTTP engine lives in `banu_core::http`. Cold start is dominated by
//! building the search index (~2 ms for 300 tracks), so it is effectively
//! instant; every connection is keep-alive so the browser pays setup once.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let mut port = std::env::var("BANU_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8080);
    let mut host = std::env::var("BANU_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let mut root = std::env::var("BANU_ROOT").unwrap_or_else(|_| ".".to_string());
    let mut threads = std::env::var("BANU_THREADS")
        .ok()
        .and_then(|t| t.parse::<usize>().ok())
        .unwrap_or(0);

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        let next = args.get(i + 1).cloned().unwrap_or_default();
        match key {
            "--port" | "-p" => port = next.parse().unwrap_or(port),
            "--host" => host = next,
            "--root" | "-r" => root = next,
            "--threads" | "-t" => threads = next.parse().unwrap_or(0),
            "--help" => {
                print_help();
                return;
            }
            _ => {}
        }
        i += 1;
    }
    if threads == 0 {
        threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .max(2);
    }

    let t0 = std::time::Instant::now();
    let app = banu_server_app::App::new(PathBuf::from(&root));
    let boot_ms = t0.elapsed().as_millis();

    let addr = format!("{host}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("banu-server: cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };

    println!("BANU MUSIC  ·  zero-dependency Rust engine");
    println!("  listening    http://{addr}");
    println!("  web player   http://{addr}/web/");
    println!(
        "  catalog      {} tracks · {} albums · {} artists",
        app.catalog.tracks.len(),
        app.catalog.albums.len(),
        app.catalog.artists.len()
    );
    println!("  boot         {boot_ms} ms · up to {threads} accept loops");

    let handler: banu_core::http::Handler = {
        let app = Arc::clone(&app);
        let f = move |req: &banu_core::http::Request| app.handle(req);
        Arc::new(f) as banu_core::http::Handler
    };

    if let Err(e) = banu_core::http::serve_on(listener, handler) {
        eprintln!("banu-server: {e}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "banu-server — BANU MUSIC\n\n  --port <n>     listen port (default 8080)\n  --host <ip>    bind address (default 0.0.0.0)\n  --root <dir>   content root (default .)\n  --threads <n>  reserved for tuning (default = cores)\n"
    );
}

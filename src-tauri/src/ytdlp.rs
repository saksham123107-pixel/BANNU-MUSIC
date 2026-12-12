//! yt-dlp bridge — resolves a search query to a directly playable audio URL.
//!
//! ## What this is for
//!
//! Every provider in the app was either preview-only (removed) or limited to
//! what its catalogue holds. yt-dlp widens the catalogue enormously, and it is
//! the one tool that can return a *complete* song rather than 30 seconds.
//!
//! ## How it runs
//!
//! yt-dlp ships as a **sidecar**: a per-platform binary bundled next to the app
//! and started by Tauri, not something the user installs. On first use the path
//! is `yt-dlp-x86_64-pc-windows-msvc.exe`, `yt-dlp-aarch64-linux-android`, and
//! so on. If the binary is absent — a dev checkout, or a platform whose sidecar
//! failed to build — every call returns a clean "not available" error and the
//! rest of the app keeps working.
//!
//! ## Deliberate limits
//!
//!   * We ask for the **audio stream URL only** (`--get-url`), never for a file
//!     download. Nothing is written to disk and nothing is re-hosted.
//!   * `--no-playlist` — one query must not turn into a 200-track dump.
//!   * The result is handed to the streaming proxy exactly like any other
//!     provider URL, so it inherits the User-Agent handling, redirect following
//!     and Range support that fixed playback for the other providers.
//!   * A hard timeout, because a hung yt-dlp child would hang the caller.

use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// How long a single resolve may take. A search-and-extract round trip is
/// normally 2–5 s; past this the site is throttling us and the caller should
/// see an error rather than a spinner.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(25);

/// Where the sidecar lives for the current target.
///
/// Tauri appends the target triple to the sidecar name, so the file next to the
/// executable is `<stem>-<triple><ext>`. We look for the exact name first and
/// then any `yt-dlp*` file in the same directory, which keeps the app working
/// if a future Tauri version changes the suffix convention.
fn sidecar_candidates() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if let Some(dir) = exe_dir {
        // The three names a Tauri bundle can produce for this platform.
        let ext = if cfg!(windows) { ".exe" } else { "" };
        for triple in [
            "x86_64-pc-windows-msvc",
            "aarch64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "aarch64-linux-android",
            "armv7-linux-androideabi",
            "i686-linux-android",
            "x86_64-linux-android",
        ] {
            out.push(dir.join(format!("yt-dlp-{triple}{ext}")));
        }
        out.push(dir.join(format!("yt-dlp{ext}")));
        // Belt and braces: any file beginning with `yt-dlp` in the app folder.
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("yt-dlp") {
                    out.push(e.path());
                }
            }
        }
    }
    out
}

/// Locate a usable yt-dlp binary, or `None` when the sidecar was not bundled.
pub fn binary() -> Option<std::path::PathBuf> {
    sidecar_candidates().into_iter().find(|p| p.is_file())
}

pub fn is_available() -> bool {
    binary().is_some()
}

/// Resolve `query` to a single directly playable audio URL.
///
/// `ytsearch1:` is yt-dlp's own search pseudo-URL: it searches, takes the first
/// hit and extracts that item, which is exactly the semantics we want.
pub async fn resolve_audio_url(query: &str) -> Result<String, String> {
    let bin = binary().ok_or_else(|| {
        "yt-dlp is not bundled with this build, so this source is unavailable".to_string()
    })?;

    // `bestaudio/best` covers sites that only publish a muxed stream.
    // `--no-warnings` keeps stderr to real errors.
    let mut cmd = Command::new(&bin);
    cmd.arg("--no-playlist")
        .arg("--no-warnings")
        .arg("--no-check-certificates")
        .arg("--skip-download")
        .arg("--get-url")
        .arg("-f")
        .arg("bestaudio/best")
        .arg(format!("ytsearch1:{query}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(RESOLVE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "yt-dlp timed out resolving this track".to_string())?
        .map_err(|e| format!("could not start yt-dlp: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        // yt-dlp prints a lot; the last non-empty line is the actual reason.
        let reason = err
            .lines()
            .filter(|l| !l.trim().is_empty())
            .next_back()
            .unwrap_or("yt-dlp could not resolve this track")
            .trim()
            .to_string();
        return Err(reason);
    }

    // With `-f bestaudio/best` on a muxed-only site, yt-dlp can print more than
    // one URL (one per format). The first playable one is what we want.
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("http://") || l.starts_with("https://"))
        .map(str::to_string)
        .ok_or_else(|| "yt-dlp returned no playable URL".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sidecar_is_reported_not_panicked() {
        // In a test build there is no bundled binary; the call must fail with a
        // sentence rather than panicking on a missing file.
        if binary().is_none() {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let err = rt.block_on(resolve_audio_url("test")).unwrap_err();
            assert!(err.contains("not bundled"), "unexpected error: {err}");
        }
    }

    #[test]
    fn candidate_names_cover_every_shipped_target() {
        // A regression here means one platform silently loses yt-dlp.
        let names: Vec<String> = sidecar_candidates()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        for t in ["aarch64-linux-android", "x86_64-pc-windows-msvc"] {
            assert!(
                names.iter().any(|n| n.contains(t.strip_suffix("-gpl").unwrap_or(t))),
                "no candidate for {t}"
            );
        }
    }
}

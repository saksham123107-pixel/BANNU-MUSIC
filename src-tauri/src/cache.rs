//! Offline cache and lyrics.
//!
//! What is cached, and what is not:
//!   * **Previews** (Deezer / iTunes 30-second clips) are cached to disk so the
//!     Downloads screen can genuinely play them without a connection. They stay
//!     labelled as previews — nothing here turns a preview into a full song.
//!   * **Audius full tracks** are *not* copied to disk. The protocol grants
//!     streaming, not redistribution, and a saved copy would be exactly that.
//!     The UI says so instead of offering a button that quietly breaks the
//!     terms.
//!   * **Lyrics** come from the local file's own tags (USLT/SYLT) when present.
//!     No lyrics provider is integrated yet, so remote tracks report "not
//!     available" rather than showing invented text.

use crate::models::Track;
use std::path::{Path, PathBuf};

pub struct CachedPreview {
    pub track: Track,
    pub file: PathBuf,
    pub bytes: u64,
    pub cached_at: i64,
}

/// The licensing rule, expressed once and testable without any I/O:
/// only previews and local files may be persisted.
pub fn check_downloadable(track: &Track) -> Result<(), String> {
    use crate::models::AudioKind;

    if track.audio == AudioKind::Unavailable {
        return Err(track
            .reason
            .clone()
            .unwrap_or_else(|| "This track has no audio available".into()));
    }
    if track.audio == AudioKind::Full && track.provider != "local" {
        return Err(
            "Full songs are streamed from the provider, not downloaded: the provider's licence covers streaming only."
                .into(),
        );
    }
    if track.provider == "local" {
        if track.local_path.is_none() {
            return Err("Local track has no path".into());
        }
        return Ok(());
    }
    match track.stream_url.as_deref() {
        Some(url) if !url.is_empty() => Ok(()),
        _ => Err("This track has no direct audio URL to cache".into()),
    }
}

/// Download a preview clip into the cache directory. Refuses anything that is
/// not explicitly a preview or a local file, so the cache can never be used as
/// a way around licensing.
pub async fn cache_preview(track: &Track, cache_dir: &Path) -> Result<PathBuf, String> {
    check_downloadable(track)?;

    if track.provider == "local" {
        // Already on disk; nothing to download.
        return track
            .local_path
            .clone()
            .map(PathBuf::from)
            .ok_or_else(|| "Local track has no path".to_string());
    }
    let url = track
        .stream_url
        .clone()
        .ok_or_else(|| "This track has no direct audio URL to cache".to_string())?;

    let dir = cache_dir.join("previews");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.mp3", safe_name(&track.id)));

    if file.exists() && std::fs::metadata(&file).map(|m| m.len() > 1024).unwrap_or(false) {
        return Ok(file);
    }

    let resp = crate::providers::http_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("download failed: HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("download interrupted: {e}"))?;
    if bytes.len() < 1024 {
        return Err("download produced an empty file".into());
    }
    std::fs::write(&file, &bytes).map_err(|e| format!("could not save the file: {e}"))?;
    Ok(file)
}

/// Remove a cached preview; returns true when a file was deleted.
pub fn delete_cached(track_id: &str, cache_dir: &Path) -> bool {
    let file = cache_dir.join("previews").join(format!("{}.mp3", safe_name(track_id)));
    std::fs::remove_file(file).is_ok()
}

pub fn clear_cache(cache_dir: &Path) -> u64 {
    let dir = cache_dir.join("previews");
    let mut freed = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                freed += meta.len();
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    freed
}

/// Files on disk, joined against the caller's stored metadata.
pub fn cached_files(cache_dir: &Path) -> Vec<(String, u64, i64)> {
    let dir = cache_dir.join("previews");
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else { return out };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry
            .file_name()
            .to_string_lossy()
            .trim_end_matches(".mp3")
            .to_string();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        out.push((name, meta.len(), mtime));
    }
    out
}

pub fn cache_size(cache_dir: &Path) -> u64 {
    cached_files(cache_dir).iter().map(|(_, b, _)| b).sum()
}

/// The file name component of a track id, without path separators.
fn safe_name(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Embedded lyrics from a local file (USLT/©lyr). Streamed tracks return
/// `Ok(None)` here because their lyrics come from LRCLIB over the network.
pub fn lyrics_for(track: &Track) -> Option<String> {
    if track.provider != "local" {
        return None;
    }
    let path = track.local_path.as_deref()?;
    lyrics_from_file(Path::new(path))
}

fn lyrics_from_file(path: &Path) -> Option<String> {
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;
    use lofty::tag::ItemKey;

    let tagged = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    // Lyric items are not exposed through an accessor method in loft 0.21; the
    // raw tag item carries them (ID3v2 USLT, Vorbis LYRICS/UNSYNCEDLYRICS, MP4
    // ©lyr). `ItemKey::Lyrics` matches all of those.
    let text = tag.get_string(&ItemKey::Lyrics)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AudioKind;

    fn preview_track(provider: &str, audio: AudioKind) -> Track {
        let mut t = Track::new(provider, "1", "Song");
        t.audio = audio;
        t.stream_url = Some("https://example.invalid/a.mp3".into());
        t
    }

    #[test]
    fn full_remote_tracks_cannot_be_downloaded() {
        let t = preview_track("audius", AudioKind::Full);
        let err = check_downloadable(&t).unwrap_err();
        assert!(err.contains("streaming only"), "got: {err}");
    }

    #[test]
    fn previews_can_be_downloaded() {
        assert!(check_downloadable(&preview_track("deezer", AudioKind::Preview)).is_ok());
        assert!(check_downloadable(&preview_track("itunes", AudioKind::Preview)).is_ok());
    }

    #[test]
    fn unavailable_tracks_are_refused() {
        let t = preview_track("deezer", AudioKind::Unavailable);
        assert!(check_downloadable(&t).is_err());
    }

    #[test]
    fn local_files_need_no_download() {
        let mut t = preview_track("local", AudioKind::Full);
        t.local_path = Some("/music/a.mp3".into());
        assert!(check_downloadable(&t).is_ok());
    }

    #[test]
    fn cache_file_names_are_safe() {
        assert_eq!(safe_name("deezer:12/34"), "deezer_12_34");
        assert!(!safe_name("audius:a/../b").contains('/'));
    }

    #[test]
    fn cache_size_of_missing_dir_is_zero() {
        assert_eq!(cache_size(std::path::Path::new("/nonexistent/bannu")), 0);
    }

    #[test]
    fn remote_tracks_have_no_embedded_lyrics() {
        assert!(lyrics_for(&preview_track("deezer", AudioKind::Preview)).is_none());
    }
}

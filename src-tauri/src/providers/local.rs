//! Local music — the only provider that plays full songs with no licensing
//! question at all, because the files are already yours.
//!
//! Reads tags and embedded artwork with `lofty`, so a folder of MP3/FLAC/M4A
//! becomes a browsable library with real metadata, artwork and durations.
//! Playback goes through Tauri's asset protocol, which lets the audio element
//! read the file without exposing the filesystem.

use super::{Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{AudioKind, Track};
use std::path::{Path, PathBuf};

/// Extensions we can read. (Playback depends on the OS codec, which for these
/// formats is present on Windows 10+ and Android 5+.)
pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "wma", "aiff", "aif",
];

pub struct Local;

impl Local {
    /// Walk `dirs` (recursively, depth-limited) and read every audio file's tags.
    pub fn scan(dirs: &[PathBuf]) -> Vec<Track> {
        let mut out = Vec::new();
        for dir in dirs {
            walk(dir, 0, &mut out);
        }
        // Stable, predictable order: artist, then album, then title.
        out.sort_by_key(|t| {
            (
                crate::models::normalise(&t.artist),
                crate::models::normalise(&t.album),
                crate::models::normalise(&t.title),
            )
        });
        out
    }

    /// Stable id for a file path, so rescans update rows instead of duplicating.
    pub fn id_for(path: &Path) -> String {
        let s = path.to_string_lossy();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in s.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        format!("local:{hash:016x}")
    }

    /// Embedded artwork, written next to the cache dir on first request.
    pub fn artwork_for(path: &Path, cache_dir: &Path) -> Option<PathBuf> {
        use lofty::file::TaggedFileExt;
        use lofty::probe::Probe;
        use lofty::tag::Accessor;

        let tagged = Probe::open(path).ok()?.read().ok()?;
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
        let picture = tag.pictures().first()?;
        let mime = picture.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
        let ext = if mime.contains("png") { "png" } else { "jpg" };
        let file = cache_dir.join(format!("{}.{ext}", Self::id_for(path).replace(':', "_")));
        if !file.exists() {
            std::fs::create_dir_all(cache_dir).ok()?;
            std::fs::write(&file, picture.data()).ok()?;
        }
        Some(file)
    }
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Track>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth + 1, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !AUDIO_EXTS.contains(&ext.as_str()) {
            continue;
        }
        if let Some(track) = read_tags(&path) {
            out.push(track);
        }
    }
}

/// Read what we can; a file without tags still becomes a playable track using
/// its filename, because refusing it would be worse for the user.
fn read_tags(path: &Path) -> Option<Track> {
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;
    use lofty::tag::Accessor;

    let mut track = Track::new("local", Local::id_for(path), String::new());
    track.local_path = Some(path.to_string_lossy().to_string());
    track.audio = AudioKind::Full;

    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        track.duration_ms = tagged.properties().duration().as_millis() as u64;
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            track.title = tag.title().map(|s| s.to_string()).unwrap_or_default();
            track.artist = tag.artist().map(|s| s.to_string()).unwrap_or_default();
            track.album = tag.album().map(|s| s.to_string()).unwrap_or_default();
            track.genre = tag.genre().map(|s| s.to_string());
            track.year = tag.year().map(|y| y as i32);
        }
    }

    if track.title.trim().is_empty() {
        track.title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unknown track".into());
    }
    if track.artist.trim().is_empty() {
        track.artist = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unknown artist".into());
    }
    track.artwork = Some(format!("localart:{}", track.provider_id.trim_start_matches("local:")));
    Some(track)
}

impl MusicProvider for Local {
    fn id(&self) -> &'static str {
        "local"
    }
    fn name(&self) -> &'static str {
        "Local files"
    }
    fn capability(&self) -> Capability {
        Capability::LocalFiles
    }
    fn note(&self) -> &'static str {
        "Your own files — full songs, always offline, no licensing question."
    }

    fn search_tracks<'a>(&'a self, _q: &'a str, _limit: usize) -> super::BoxFut<'a, Result<Vec<Track>>> {
        // Searching local files happens in SQLite (FTS), not here: this adapter
        // only turns a stored row into a playable stream.
        Box::pin(async { Ok(Vec::new()) })
    }
    fn search_artists<'a>(&'a self, _q: &'a str, _limit: usize) -> super::BoxFut<'a, Result<Vec<crate::models::Artist>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn search_albums<'a>(&'a self, _q: &'a str, _limit: usize) -> super::BoxFut<'a, Result<Vec<crate::models::Album>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn trending(&self, _limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn artist_tracks(&self, _id: &str, _limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn album_tracks(&self, _id: &str) -> super::BoxFut<'_, Result<(crate::models::Album, Vec<Track>)>> {
        Box::pin(async { Err(ProviderError::Unsupported("local albums".into())) })
    }

    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        let path = track.local_path.clone();
        Box::pin(async move {
            let path = path.ok_or_else(|| ProviderError::Api("local track has no path".into()))?;
            Ok(StreamTarget {
                // Converted to an asset:// URL by the command layer, which knows
                // the asset-protocol scope. Keeping the raw path here keeps this
                // adapter testable without Tauri.
                url: path,
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_stable_and_path_dependent() {
        let a = Local::id_for(Path::new("C:/Music/a.mp3"));
        let b = Local::id_for(Path::new("C:/Music/a.mp3"));
        let c = Local::id_for(Path::new("C:/Music/b.mp3"));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("local:"));
    }

    #[test]
    fn recognises_audio_extensions() {
        for ext in ["mp3", "FLAC", "m4a", "ogg", "opus"] {
            assert!(AUDIO_EXTS.contains(&ext.to_ascii_lowercase().as_str()), "{ext}");
        }
        assert!(!AUDIO_EXTS.contains(&"txt"));
    }
}

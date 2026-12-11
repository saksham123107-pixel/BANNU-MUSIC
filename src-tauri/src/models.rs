//! Core data model shared by every provider, the database and the UI.
//!
//! One `Track` shape for the whole app, whether it came from Audius, Deezer,
//! iTunes or the user's own disk. Providers normalise into these types; the UI
//! never sees provider-specific JSON.

use serde::{Deserialize, Serialize};

/// Where a track's audio can actually come from.
///
/// This is the honesty boundary of the whole app: the UI shows a full-play
/// affordance only for `Full`, a 30-second badge for `Preview`, and disables
/// playback entirely for `Unavailable` rather than faking a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioKind {
    /// Authorised full-length stream (Audius, local files, licensed feeds).
    Full,
    /// A short official preview (Deezer, iTunes).
    Preview,
    /// Metadata only — the provider gives us nothing playable.
    Unavailable,
}

impl AudioKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AudioKind::Full => "full",
            AudioKind::Preview => "preview",
            AudioKind::Unavailable => "unavailable",
        }
    }
}

/// A playable or discoverable track.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    /// Stable global id: `"<provider>:<provider_id>"`.
    pub id: String,
    pub provider: String,
    pub provider_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub duration_ms: u64,
    pub artwork: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub audio: AudioKind,
    /// Direct stream URL when the provider exposes one without a token.
    /// `None` means the URL must be resolved when the user presses play.
    pub stream_url: Option<String>,
    /// ISRC when the provider supplies it — used for cross-provider matching.
    pub isrc: Option<String>,
    pub explicit: bool,
    /// For local files: absolute path on disk.
    pub local_path: Option<String>,
    /// Human-readable reason when `audio` is `Unavailable`.
    pub reason: Option<String>,
}

impl Track {
    pub fn new(provider: &str, provider_id: impl Into<String>, title: impl Into<String>) -> Self {
        let provider_id = provider_id.into();
        Track {
            id: format!("{provider}:{provider_id}"),
            provider: provider.to_string(),
            provider_id,
            title: title.into(),
            artist: String::new(),
            artist_id: None,
            album: String::new(),
            album_id: None,
            duration_ms: 0,
            artwork: None,
            genre: None,
            year: None,
            audio: AudioKind::Unavailable,
            stream_url: None,
            isrc: None,
            explicit: false,
            local_path: None,
            reason: None,
        }
    }

    pub fn playable(&self) -> bool {
        self.audio != AudioKind::Unavailable
    }

    /// Fuzzy identity used for duplicate detection across providers:
    /// normalised title + primary artist, with "feat." credits removed from
    /// both, punctuation stripped and case folded.
    pub fn match_key(&self) -> String {
        format!("{}|{}", strip_feature_credit(&self.title), primary_artist(&self.artist))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub provider: String,
    pub name: String,
    pub image: Option<String>,
    pub followers: Option<u64>,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub artwork: Option<String>,
    pub track_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    /// Local (user-created) playlist id, or `provider:id` for a remote one.
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub artwork: Option<String>,
    pub track_count: u32,
    pub provider: String,
    pub created_at: Option<i64>,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub title: String,
    pub subtitle: Option<String>,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub query: String,
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub playlists: Vec<Playlist>,
    /// Providers that answered, and those that failed (with why) — surfaced in
    /// the UI so a partial result set never looks like a complete one.
    pub providers_ok: Vec<String>,
    pub providers_failed: Vec<ProviderError>,
    pub took_ms: u64,
    /// Internal cache field for `Aggregator::search_tracks_only`. Never sent to
    /// the UI (the frontend contract is unchanged); skipped so the JSON stays
    /// identical to what the app already expects.
    #[serde(skip)]
    pub tracks_only: Option<Vec<Track>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderError {
    pub provider: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Full songs, previews only, metadata only or local files.
    pub capability: String,
    pub note: String,
    pub healthy: Option<bool>,
}

/// Lowercase, strip accents-ish punctuation and collapse whitespace, so that
/// "Daft Punk — Get Lucky (feat. Pharrell)" matches "get lucky".
pub fn normalise(s: &str) -> String {
    let lowered = s.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    let mut last_space = true;
    for ch in lowered.chars() {
        let keep = ch.is_alphanumeric();
        if keep {
            for c in ch.to_lowercase() {
                out.push(c);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Remove a featured-artist tail and bracketed qualifiers from a title:
/// "Get Lucky (feat. Pharrell)" → "get lucky", "Song - Remastered" → "song".
pub fn strip_feature_credit(title: &str) -> String {
    let mut base = title.to_string();
    if let Some(idx) = base.to_lowercase().find("(feat") {
        base.truncate(idx);
    }
    if let Some(idx) = base.to_lowercase().find("(ft.") {
        base.truncate(idx);
    }
    if let Some(idx) = base.to_lowercase().find(" feat. ") {
        base.truncate(idx);
    }
    if let Some(idx) = base.to_lowercase().find(" ft. ") {
        base.truncate(idx);
    }
    // Drop a trailing "- Remastered 2011"-style suffix, which providers append
    // inconsistently to otherwise identical songs.
    if let Some((head, tail)) = base.rsplit_once(" - ") {
        let t = tail.to_lowercase();
        if t.contains("remaster") || t.contains("version") || t.contains("live") || t.contains("edit") {
            base = head.to_string();
        }
    }
    normalise(&base)
}

/// The first credited artist: "A feat. B", "A & B", "A, B" → "a".
pub fn primary_artist(artist: &str) -> String {
    let cut = artist
        .split(['&', ',', ';', '/'])
        .next()
        .unwrap_or(artist);
    let cut = cut
        .split("feat.")
        .next()
        .unwrap_or(cut)
        .split("ft.")
        .next()
        .unwrap_or(cut);
    normalise(cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_key_ignores_case_punctuation_and_features() {
        let mut a = Track::new("deezer", "1", "Get Lucky (feat. Pharrell Williams)");
        a.artist = "Daft Punk".into();
        let mut b = Track::new("itunes", "2", "get lucky");
        b.artist = "Daft Punk feat. Pharrell".into();
        assert_eq!(a.match_key(), b.match_key());
    }

    #[test]
    fn title_qualifiers_are_ignored_when_matching() {
        assert_eq!(strip_feature_credit("Get Lucky (feat. Pharrell Williams)"), "get lucky");
        assert_eq!(strip_feature_credit("Song - Remastered 2011"), "song");
        assert_eq!(strip_feature_credit("Tum Hi Ho"), "tum hi ho");
    }

    #[test]
    fn primary_artist_splits_credits() {
        assert_eq!(primary_artist("Arijit Singh & Pritam"), "arijit singh");
        assert_eq!(primary_artist("A, B, C"), "a");
    }

    #[test]
    fn unavailable_tracks_are_not_playable() {
        let t = Track::new("deezer", "9", "x");
        assert!(!t.playable());
    }
}

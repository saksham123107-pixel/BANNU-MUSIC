//! "Web" provider — full-length audio resolved through yt-dlp.
//!
//! This provider does not have a catalogue of its own. It answers a *search*
//! with one result per query (resolved lazily, when the user presses play) and
//! is deliberately kept out of the generic multi-provider search fan-out: every
//! fan-out hit would spawn a yt-dlp process, and eleven of those per Home load
//! is the difference between a fast app and a slow one.
//!
//! It is used exactly where it earns its cost — as the last resort in
//! `resolve_stream` when a track has no playable source anywhere else, and by
//! the explicit "Play from the web" action, which asks for one specific query.
//!
//! ## Honesty
//!
//! Results from here carry `audio = Full` only because yt-dlp returns a
//! complete stream; if extraction fails, the call fails and the UI reports it.
//! We never synthesise a URL we did not get back from the extractor.

use super::{Capability, MusicProvider, ProviderError, Result, StreamTarget};
use crate::models::{Album, Artist, AudioKind, Track};
use crate::ytdlp;

pub struct WebAudio;

impl WebAudio {
    pub fn new() -> Self {
        WebAudio
    }

    /// Build the single placeholder result for a query. The real URL is
    /// resolved on play, so search stays instant and we do not hammer the
    /// extractor for rows the user never opens.
    fn track_for(query: &str) -> Track {
        let mut t = Track::new("web", slug(query), title_of(query));
        t.artist = String::new();
        t.audio = AudioKind::Full;
        t.reason = None;
        t
    }
}

impl Default for WebAudio {
    fn default() -> Self {
        Self::new()
    }
}

/// A stable id for a query string, so the same search twice yields the same
/// track id and the player can recognise it in a queue.
fn slug(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '-' || ch == '_' {
            if !out.ends_with('-') {
                out.push('-');
            }
        }
    }
    out.trim_matches('-').to_string()
}

/// "kesariya arijit singh" -> "Kesariya Arijit Singh" for display, so a web row
/// does not read like a raw search box.
fn title_of(query: &str) -> String {
    query
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl MusicProvider for WebAudio {
    fn id(&self) -> &'static str {
        "web"
    }

    fn name(&self) -> &'static str {
        "Web (yt-dlp)"
    }

    fn capability(&self) -> Capability {
        Capability::FullPlayback
    }

    fn note(&self) -> &'static str {
        "Full-length audio resolved by yt-dlp. Requires the bundled extractor; one process per track."
    }

    /// One result per query, and only when the extractor is actually present.
    /// Without the sidecar this provider returns nothing rather than offering a
    /// row that cannot play.
    fn search_tracks<'a>(
        &'a self,
        query: &'a str,
        limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Track>>> {
        Box::pin(async move {
            if query.trim().is_empty() || limit == 0 || !ytdlp::is_available() {
                return Ok(Vec::new());
            }
            Ok(vec![Self::track_for(query.trim())])
        })
    }

    fn search_artists<'a>(
        &'a self,
        _query: &'a str,
        _limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Artist>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn search_albums<'a>(
        &'a self,
        _query: &'a str,
        _limit: usize,
    ) -> super::BoxFut<'a, Result<Vec<Album>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn trending(&self, _limit: usize) -> super::BoxFut<'_, Result<Vec<Track>>> {
        // There is no such thing as "trending on the web extractor". Returning
        // an empty list is the honest answer; a fabricated chart would not be.
        Box::pin(async { Ok(Vec::new()) })
    }

    fn artist_tracks(
        &self,
        _artist_id: &str,
        _limit: usize,
    ) -> super::BoxFut<'_, Result<Vec<Track>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn album_tracks(
        &self,
        _album_id: &str,
    ) -> super::BoxFut<'_, Result<(Album, Vec<Track>)>> {
        Box::pin(async {
            Err(ProviderError::Unsupported(
                "the web extractor has no albums".into(),
            ))
        })
    }

    /// The only place the extractor is actually run.
    fn resolve_stream(&self, track: &Track) -> super::BoxFut<'_, Result<StreamTarget>> {
        let query = if track.title.trim().is_empty() {
            track.provider_id.replace('-', " ")
        } else if track.artist.trim().is_empty() {
            track.title.clone()
        } else {
            format!("{} {}", track.title, track.artist)
        };
        Box::pin(async move {
            let url = ytdlp::resolve_audio_url(&query)
                .await
                .map_err(ProviderError::Unsupported)?;
            Ok(StreamTarget {
                url,
                kind: AudioKind::Full,
                headers: Vec::new(),
            })
        })
    }

    /// Off by default: see the module note. Turning this on would spawn one
    /// extractor process per fan-out slot.
    fn in_search_fanout(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_is_stable_and_url_safe() {
        assert_eq!(slug("Kesariya — Arijit Singh"), "kesariya-arijit-singh");
        assert_eq!(slug("  Tum Hi Ho  "), "tum-hi-ho");
    }

    #[test]
    fn title_is_tidied_for_display() {
        assert_eq!(title_of("kesariya arijit singh"), "Kesariya Arijit Singh");
    }

    #[test]
    fn web_rows_are_not_in_the_generic_fanout() {
        assert!(!WebAudio::new().in_search_fanout());
    }
}

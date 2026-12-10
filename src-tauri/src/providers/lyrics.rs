//! LRCLIB — a free, community-maintained lyrics database with **time-synced**
//! lyrics. No API key, no OAuth, no scraping: it is a plain JSON endpoint.
//!
//! This is what makes the lyrics pane in the player real instead of an empty
//! state. It covers a deep catalogue of Hindi/Punjabi/Tamil material alongside
//! Western tracks, and it serves two useful shapes:
//!   * `syncedLyrics` — standard LRC, `[00:21.98] line of the song`
//!   * `plainLyrics`  — unsynced text, used when timings are missing
//!
//! Honesty notes:
//!   * Lyrics are community-contributed; a miss is common and is reported as a
//!     miss, never replaced with placeholder prose.
//!   * Multiple versions of a song exist with different durations (a 262 s cut
//!     and a 362 s cut), so the closest duration wins. Picking blindly would
//!     drift the highlight off the beat.

use super::{http_client, ProviderError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SEARCH: &str = "https://lrclib.net/api/search";

/// One timed line, in the shape the player's lyric pane wants.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    /// Start offset in milliseconds from the beginning of the track.
    pub time_ms: u64,
    pub text: String,
}

/// What we hand to the UI. `synced` is empty for unsynced lyrics.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    pub plain: Option<String>,
    pub synced: Vec<LyricLine>,
    /// Which service supplied this, for an honest attribution line.
    pub source: String,
    /// Direct link to the lyrics record, so the credit can be clickable.
    pub url: Option<String>,
}

pub struct LrcLib;

impl LrcLib {
    /// Looks up lyrics for a title/artist/album triple.
    /// `duration_ms` is used only to disambiguate between versions.
    pub async fn lookup(
        &self,
        title: &str,
        artist: &str,
        album: Option<&str>,
        duration_ms: u64,
        instrumental_ok: bool,
    ) -> Result<Option<LyricsPayload>> {
        if title.trim().is_empty() {
            return Ok(None);
        }
        let resp = http_client()
            .get(SEARCH)
            .query(&[("q", format!("{} {}", title.trim(), artist.trim()).trim())])
            .header("Lrclib-Client", "BANNU-MUSIC (desktop/Android)")
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ProviderError::RateLimited {
                retry_after_ms: 3_000,
            });
        }
        if !resp.status().is_success() {
            return Err(ProviderError::Api(format!("HTTP {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| ProviderError::Parse(e.to_string()))?;
        let Some(items) = body.as_array() else {
            return Ok(None);
        };

        let Some(item) = pick_best(items, title, artist, album, duration_ms, instrumental_ok) else {
            return Ok(None);
        };

        let synced_raw = item.get("syncedLyrics").and_then(|v| v.as_str());
        let plain_raw = item.get("plainLyrics").and_then(|v| v.as_str());

        let synced = synced_raw.map(parse_lrc).unwrap_or_default();
        let plain = plain_raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if synced.is_empty() && plain.is_none() {
            // The row exists but the community never filled it in.
            return Ok(None);
        }

        Ok(Some(LyricsPayload {
            plain,
            synced,
            source: "LRCLIB".to_string(),
            url: item
                .get("id")
                .and_then(|v| v.as_i64())
                .map(|id| format!("https://lrclib.net/db/{id}")),
        }))
    }
}

/// Chooses the version whose duration is closest to what is playing.
/// Returns `None` when nothing in the result set is actually this song.
fn pick_best<'a>(
    items: &'a [Value],
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_ms: u64,
    instrumental_ok: bool,
) -> Option<&'a Value> {
    let want_title = normalise(title);
    let want_artist = normalise(artist);
    let want_album = album.map(normalise);

    let mut scored: Vec<(i64, &Value)> = items
        .iter()
        .filter_map(|item| {
            let t = item.get("trackName").and_then(|v| v.as_str())?;
            let a = item
                .get("artistName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // Lyrics for a different song are worse than no lyrics.
            if normalise(t) != want_title {
                return None;
            }
            // Either name containing the other covers "Arijit Singh" vs
            // "Arijit Singh & Pritam" and "Pritam, Arijit Singh".
            let got_artist = normalise(a);
            if !want_artist.is_empty()
                && !got_artist.contains(want_artist.as_str())
                && !want_artist.contains(got_artist.as_str())
            {
                return None;
            }
            let instrumental = item
                .get("instrumental")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if instrumental && !instrumental_ok {
                return None;
            }

            let mut score = 0i64;
            // Duration closeness dominates: within ~2 s is effectively a match.
            if duration_ms > 0 {
                if let Some(d) = item.get("duration").and_then(|v| v.as_f64()) {
                    let delta_ms = (d * 1000.0 - duration_ms as f64).abs();
                    score += 1_000 - (delta_ms / 100.0).min(1_000.0) as i64;
                }
            }
            if let (Some(wanted), Some(got)) = (
                want_album.as_deref(),
                item.get("albumName").and_then(|v| v.as_str()),
            ) {
                if normalise(got) == wanted {
                    score += 50;
                }
            }
            // Prefer rows that actually carry timings.
            if item.get("syncedLyrics").and_then(|v| v.as_str()).is_some() {
                score += 200;
            }
            Some((score, item))
        })
        .collect();

    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.first().map(|(_, item)| *item)
}

fn normalise(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Parses LRC into timed lines. Handles `[mm:ss.xx]`, `[mm:ss]`, multiple tags
/// on one line, and the `[00:12.34][00:56.78]` repeat form.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines: Vec<LyricLine> = Vec::new();
    for row in raw.lines() {
        let row = row.trim();
        if row.is_empty() {
            continue;
        }
        let mut rest = row;
        let mut stamps: Vec<u64> = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[1..end];
            // Skip metadata tags like [ar:Artist] / [offset:+100].
            if let Some(ms) = parse_stamp(tag) {
                stamps.push(ms);
            }
            rest = &rest[end + 1..];
        }
        let text = rest.trim();
        for ms in stamps {
            lines.push(LyricLine {
                time_ms: ms,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    // Drop leading blank timed lines that would show an empty active row.
    while lines.first().map(|l| l.text.is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    lines
}

fn parse_stamp(tag: &str) -> Option<u64> {
    let (mm, ss) = tag.split_once(':')?;
    let minutes: u64 = mm.trim().parse().ok()?;
    let (secs, frac) = match ss.split_once('.') {
        Some((s, f)) => (s, f),
        None => (ss, ""),
    };
    let seconds: u64 = secs.trim().parse().ok()?;
    let millis: u64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac.get(0..3)?.parse().ok()?,
    };
    Some((minutes * 60 + seconds) * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_basic_lrc() {
        let raw = "[00:21.98] Pehli baar\n[00:26.10] Dekha tujhe";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 21_980);
        assert_eq!(lines[0].text, "Pehli baar");
        assert_eq!(lines[1].time_ms, 26_100);
    }

    #[test]
    fn handles_metadata_and_multiple_stamps() {
        let raw = "[ar:Arijit Singh]\n[00:12.34][00:56.78] repeat";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_340);
        assert_eq!(lines[1].time_ms, 56_780);
        assert_eq!(lines[0].text, "repeat");
    }

    #[test]
    fn handles_short_frac_and_no_frac() {
        assert_eq!(parse_stamp("00:05.5"), Some(5_500));
        assert_eq!(parse_stamp("01:05"), Some(65_000));
        assert_eq!(parse_stamp("ar:Nope"), None);
    }

    #[test]
    fn picks_closest_duration() {
        let items = vec![
            json!({"trackName":"Apna Bana Le","artistName":"Arijit Singh","duration":362.0,
                   "plainLyrics":"wrong cut"}),
            json!({"trackName":"Apna Bana Le","artistName":"Arijit Singh","duration":262.0,
                   "syncedLyrics":"[00:10.00] right cut","plainLyrics":"right"}),
        ];
        let best = pick_best(&items, "Apna Bana Le", "Arijit Singh", None, 262_000, false).unwrap();
        assert_eq!(best.get("duration").unwrap().as_f64(), Some(262.0));
    }

    #[test]
    fn rejects_different_song() {
        let items = vec![json!({"trackName":"Some Other Song","artistName":"X","plainLyrics":"a"})];
        assert!(pick_best(&items, "Apna Bana Le", "Arijit Singh", None, 0, false).is_none());
    }

    #[test]
    fn skips_instrumental_unless_allowed() {
        let items = vec![
            json!({"trackName":"Song","artistName":"A","instrumental":true,"plainLyrics":"x"}),
        ];
        assert!(pick_best(&items, "Song", "A", None, 0, false).is_none());
        assert!(pick_best(&items, "Song", "A", None, 0, true).is_some());
    }

    #[test]
    fn matches_featured_artist_credit() {
        let items = vec![json!({
            "trackName":"Tum Hi Ho","artistName":"Arijit Singh, Mithoon",
            "syncedLyrics":"[00:01.00] x"
        })];
        assert!(pick_best(&items, "Tum Hi Ho", "Arijit Singh", None, 0, false).is_some());
    }
}

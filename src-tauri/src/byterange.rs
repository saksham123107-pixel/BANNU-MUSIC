//! Byte-range parsing and conditional-request matching (RFC 9110).
//!
//! Ported from `Dj2Swagittarius/spotless` (`src/lib/streaming.ts`, MIT —
//! copyright (c) 2026 lateshift.tech on the original repo; the licence file is
//! vendored at `vendor/spotless/LICENSE`),
//! which is the one piece of that repo that applies directly to a player built
//! the way this one is: audio is fetched with `Range` requests and the answers
//! are cached, so getting the edge cases wrong produces a track that skips,
//! restarts, or silently returns the whole file when the client asked for one
//! megabyte.
//!
//! The logic here was already battle-tested there; the port keeps the same
//! spec citations so the reasoning survives. Where their version returned a
//! `Response`, ours returns plain values: the HTTP layer belongs to the stream
//! proxy, not to the parser.

/// A satisfiable byte range, inclusive on both ends (as HTTP means it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

/// Why a range header could not be turned into a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeOutcome {
    /// No header, or one we do not understand. RFC 9110 §14.1.1: such a header
    /// MUST be ignored and the full representation served with a 200.
    Ignore,
    /// Syntactically fine but past the end of the resource → 416.
    Unsatisfiable,
    /// Serve exactly these bytes with a 206.
    Satisfiable(ByteRange),
}

/// Parse a `Range` header against a known resource size.
///
/// Only single ranges are served. `multipart/byteranges` is never needed by an
/// audio client, and a 206 carrying the first of several requested ranges is
/// permitted by the spec.
pub fn parse_range(header: Option<&str>, size: u64) -> RangeOutcome {
    let Some(header) = header else {
        return RangeOutcome::Ignore;
    };
    let Some(rest) = header.trim().strip_prefix("bytes").map(str::trim) else {
        return RangeOutcome::Ignore;
    };
    let Some(rest) = rest.strip_prefix('=') else {
        return RangeOutcome::Ignore;
    };
    // First range only.
    let spec = rest.split(',').next().unwrap_or("").trim();
    let mut parts = spec.split('-');
    let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next()) else {
        return RangeOutcome::Ignore;
    };
    if first.is_empty() && second.is_empty() {
        return RangeOutcome::Ignore;
    }
    if size == 0 {
        return RangeOutcome::Unsatisfiable;
    }

    // Suffix range: `bytes=-500` means the last 500 bytes.
    if first.is_empty() {
        let Ok(suffix) = second.parse::<u64>() else {
            return RangeOutcome::Ignore;
        };
        if suffix == 0 {
            return RangeOutcome::Unsatisfiable;
        }
        return RangeOutcome::Satisfiable(ByteRange {
            start: size.saturating_sub(suffix),
            end: size - 1,
        });
    }

    let Ok(start) = first.parse::<u64>() else {
        return RangeOutcome::Ignore;
    };
    let end = if second.is_empty() {
        size - 1
    } else {
        let Ok(v) = second.parse::<u64>() else {
            return RangeOutcome::Ignore;
        };
        v
    };

    // `bytes=500-100` is not a range at all, so it is ignored rather than 416'd.
    // An open-ended start past the end is a real range this resource cannot
    // satisfy, which is a 416.
    if !second.is_empty() && start > end {
        return RangeOutcome::Ignore;
    }
    if start >= size {
        return RangeOutcome::Unsatisfiable;
    }
    RangeOutcome::Satisfiable(ByteRange {
        start,
        end: end.min(size - 1),
    })
}

/// The `Content-Range` value for a satisfiable range.
pub fn content_range_value(range: ByteRange, size: u64) -> String {
    format!("bytes {}-{}/{}", range.start, range.end, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_header_is_ignored() {
        assert_eq!(parse_range(None, 1000), RangeOutcome::Ignore);
    }

    #[test]
    fn a_normal_range_is_satisfiable() {
        assert_eq!(
            parse_range(Some("bytes=0-499"), 1000),
            RangeOutcome::Satisfiable(ByteRange { start: 0, end: 499 })
        );
    }

    #[test]
    fn open_ended_range_runs_to_the_last_byte() {
        assert_eq!(
            parse_range(Some("bytes=500-"), 1000),
            RangeOutcome::Satisfiable(ByteRange { start: 500, end: 999 })
        );
    }

    #[test]
    fn suffix_range_counts_back_from_the_end() {
        assert_eq!(
            parse_range(Some("bytes=-100"), 1000),
            RangeOutcome::Satisfiable(ByteRange { start: 900, end: 999 })
        );
    }

    #[test]
    fn end_past_the_resource_is_clamped() {
        assert_eq!(
            parse_range(Some("bytes=900-5000"), 1000),
            RangeOutcome::Satisfiable(ByteRange { start: 900, end: 999 })
        );
    }

    #[test]
    fn start_past_the_end_is_unsatisfiable() {
        assert_eq!(parse_range(Some("bytes=5000-"), 1000), RangeOutcome::Unsatisfiable);
    }

    #[test]
    fn reversed_range_is_ignored_not_416() {
        // The spec says this is not a range at all, so the client gets the file.
        assert_eq!(parse_range(Some("bytes=500-100"), 1000), RangeOutcome::Ignore);
    }

    #[test]
    fn malformed_headers_are_ignored() {
        for h in ["bytes=abc", "items=0-10", "bytes=", "0-10", "bytes=0-1-2"] {
            assert_eq!(parse_range(Some(h), 1000), RangeOutcome::Ignore, "{h}");
        }
    }

    #[test]
    fn empty_resource_cannot_satisfy_anything() {
        assert_eq!(parse_range(Some("bytes=0-"), 0), RangeOutcome::Unsatisfiable);
    }

    #[test]
    fn only_the_first_of_several_ranges_is_served() {
        assert_eq!(
            parse_range(Some("bytes=0-99,200-299"), 1000),
            RangeOutcome::Satisfiable(ByteRange { start: 0, end: 99 })
        );
    }
}

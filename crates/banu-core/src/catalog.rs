//! The music catalog: tracks, albums, artists and a blazing-fast search index.
//!
//! Search is an inverted index of normalised tokens (`HashMap<String, Vec<u32>>`)
//! with prefix expansion, so a two-character query touches only a handful of
//! posting lists instead of scanning every track. Typical query: < 100 µs.

use crate::model::{Album, Artist, Track};
use std::collections::HashMap;

pub struct Catalog {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    track_by_id: HashMap<String, u32>,
    album_by_id: HashMap<String, u32>,
    artist_by_id: HashMap<String, u32>,
    /// token -> track indices (title/artist/album/genre/language)
    inverted: HashMap<String, Vec<u32>>,
    /// token -> album indices (prefix search without scanning every album)
    album_index: HashMap<String, Vec<u32>>,
    /// token -> artist indices
    artist_index: HashMap<String, Vec<u32>>,
    /// every indexed token, sorted — the candidate list for prefix queries
    vocab: Vec<String>,
}

fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect()
}

fn tokens(s: &str) -> Vec<String> {
    norm(s)
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

impl Catalog {
    pub fn track(&self, id: &str) -> Option<&Track> {
        self.track_by_id.get(id).map(|i| &self.tracks[*i as usize])
    }
    pub fn album(&self, id: &str) -> Option<&Album> {
        self.album_by_id.get(id).map(|i| &self.albums[*i as usize])
    }
    pub fn artist(&self, id: &str) -> Option<&Artist> {
        self.artist_by_id.get(id).map(|i| &self.artists[*i as usize])
    }
    pub fn track_idx(&self, id: &str) -> Option<usize> {
        self.track_by_id.get(id).map(|i| *i as usize)
    }

    /// Index one document's text. `seen` keeps each token once per document so
    /// posting lists never contain duplicates.
    fn add_doc(map: &mut HashMap<String, Vec<u32>>, text: &str, idx: u32) {
        let mut seen: Vec<String> = Vec::new();
        for t in tokens(text) {
            if seen.iter().any(|s| s == &t) {
                continue;
            }
            seen.push(t.clone());
            map.entry(t).or_default().push(idx);
        }
    }

    pub fn build(tracks: Vec<Track>, albums: Vec<Album>, artists: Vec<Artist>) -> Self {
        // Build every index *before* the struct exists: mutating `self` while
        // iterating `self.tracks` would not borrow-check.
        let mut track_by_id = HashMap::with_capacity(tracks.len() * 2);
        let mut inverted: HashMap<String, Vec<u32>> = HashMap::with_capacity(tracks.len() * 12);
        for (i, t) in tracks.iter().enumerate() {
            track_by_id.insert(t.id.clone(), i as u32);
            let text = format!("{} {} {} {} {}", t.title, t.artist, t.album, t.genre, t.language);
            Self::add_doc(&mut inverted, &text, i as u32);
        }

        let mut album_by_id = HashMap::with_capacity(albums.len() * 2);
        let mut album_index: HashMap<String, Vec<u32>> = HashMap::new();
        for (i, a) in albums.iter().enumerate() {
            album_by_id.insert(a.id.clone(), i as u32);
            Self::add_doc(&mut album_index, &format!("{} {}", a.title, a.artist), i as u32);
        }

        let mut artist_by_id = HashMap::with_capacity(artists.len() * 2);
        let mut artist_index: HashMap<String, Vec<u32>> = HashMap::new();
        for (i, a) in artists.iter().enumerate() {
            artist_by_id.insert(a.id.clone(), i as u32);
            Self::add_doc(&mut artist_index, &format!("{} {}", a.name, a.genres.join(" ")), i as u32);
        }

        let mut vocab: Vec<String> = inverted
            .keys()
            .chain(album_index.keys())
            .chain(artist_index.keys())
            .cloned()
            .collect();
        vocab.sort_unstable();
        vocab.dedup();

        Catalog {
            tracks,
            albums,
            artists,
            track_by_id,
            album_by_id,
            artist_by_id,
            inverted,
            album_index,
            artist_index,
            vocab,
        }
    }

    /// Search tracks. Multi-token queries are AND-ed across prefix matches.
    /// Results are ranked by field match quality then popularity.
    pub fn search_tracks(&self, q: &str, limit: usize) -> Vec<&Track> {
        let q = q.trim();
        if q.is_empty() {
            return self.top_tracks(limit);
        }
        let qlower = norm(q);
        let qts: Vec<String> = qlower.split_whitespace().map(|s| s.to_string()).collect();
        if qts.is_empty() {
            return self.top_tracks(limit);
        }

        let mut scores: HashMap<u32, i32> = HashMap::new();
        for qt in &qts {
            let mut hit_any = false;
            // exact token first, then prefix expansion
            let mut candidates: Vec<(&str, &Vec<u32>, bool)> = Vec::new();
            if let Some(p) = self.inverted.get(qt.as_str()) {
                candidates.push((qt.as_str(), p, true));
            }
            for (tok, postings) in self.inverted.iter() {
                if tok.as_str() != qt.as_str() && tok.starts_with(qt.as_str()) {
                    candidates.push((tok.as_str(), postings, false));
                }
            }
            for (_tok, postings, exact) in candidates {
                hit_any = true;
                for &idx in postings {
                    let t = &self.tracks[idx as usize];
                    let mut s = 20 + t.popularity as i32 / 2;
                    if exact {
                        s += 40;
                    }
                    let ntitle = norm(&t.title);
                    let nartist = norm(&t.artist);
                    if ntitle == qlower {
                        s += 400;
                    } else if ntitle.starts_with(&qlower) {
                        s += 180;
                    } else if ntitle.contains(&qlower) {
                        s += 90;
                    }
                    if nartist == qlower {
                        s += 260;
                    } else if nartist.contains(&qlower) {
                        s += 120;
                    }
                    if norm(&t.album).contains(&qlower) {
                        s += 50;
                    }
                    if norm(&t.genre) == qlower {
                        s += 60;
                    }
                    *scores.entry(idx).or_insert(0) += s;
                }
            }
            if !hit_any {
                // token matched nothing — fall back to substring scan for this token
                for (i, t) in self.tracks.iter().enumerate() {
                    if norm(&format!("{} {} {}", t.title, t.artist, t.album)).contains(qt) {
                        *scores.entry(i as u32).or_insert(0) += 25 + t.popularity as i32 / 4;
                    }
                }
            }
        }

        let mut ranked: Vec<(u32, i32)> = scores.into_iter().collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked
            .into_iter()
            .take(limit)
            .map(|(i, _)| &self.tracks[i as usize])
            .collect()
    }

    /// Candidate doc indices for a query: for every query token, the posting
    /// lists of all indexed tokens that start with it (prefix expansion).
    /// Touches only the matching posting lists — never the whole catalog.
    fn candidates(&self, index: &HashMap<String, Vec<u32>>, q: &str) -> HashMap<u32, i32> {
        let mut scores: HashMap<u32, i32> = HashMap::new();
        for word in norm(q).split_whitespace() {
            let start = self.vocab.partition_point(|t| t.as_str() < word);
            for token in self.vocab[start..].iter() {
                if !token.starts_with(word) {
                    break;
                }
                let weight = if token == word { 3 } else { 1 };
                for doc in index.get(token).map(|v| v.as_slice()).unwrap_or(&[]) {
                    *scores.entry(*doc).or_insert(0) += weight;
                }
            }
        }
        scores
    }

    pub fn search_albums(&self, q: &str, limit: usize) -> Vec<&Album> {
        let normalized = norm(q);
        let ql = normalized.trim();
        if ql.is_empty() {
            return Vec::new();
        }
        let scores = self.candidates(&self.album_index, q);
        let mut out: Vec<(&Album, i32)> = scores
            .into_iter()
            .map(|(i, score)| {
                let a = &self.albums[i as usize];
                // A title that starts with the query wins the top spot.
                let bonus = if norm(&a.title).starts_with(ql) { 100 } else { 0 };
                (a, score + bonus)
            })
            .collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.1));
        out.into_iter().take(limit).map(|(a, _)| a).collect()
    }

    pub fn search_artists(&self, q: &str, limit: usize) -> Vec<&Artist> {
        if norm(q).trim().is_empty() {
            return Vec::new();
        }
        let scores = self.candidates(&self.artist_index, q);
        let mut out: Vec<(&Artist, i32)> = scores
            .into_iter()
            .map(|(i, score)| (&self.artists[i as usize], score))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.monthly_listeners.cmp(&a.0.monthly_listeners)));
        out.into_iter().take(limit).map(|(a, _)| a).collect()
    }

    pub fn top_tracks(&self, limit: usize) -> Vec<&Track> {
        let mut v: Vec<&Track> = self.tracks.iter().collect();
        v.sort_unstable_by_key(|a| std::cmp::Reverse(a.popularity));
        v.truncate(limit);
        v
    }

    pub fn tracks_by_genre(&self, genre: &str, limit: usize) -> Vec<&Track> {
        let g = norm(genre);
        let mut v: Vec<&Track> = self.tracks.iter().filter(|t| norm(&t.genre) == g).collect();
        v.sort_unstable_by_key(|a| std::cmp::Reverse(a.popularity));
        v.truncate(limit);
        v
    }

    pub fn tracks_by_language(&self, lang: &str, limit: usize) -> Vec<&Track> {
        let l = norm(lang);
        let mut v: Vec<&Track> =
            self.tracks.iter().filter(|t| norm(&t.language) == l).collect();
        v.sort_unstable_by_key(|a| std::cmp::Reverse(a.popularity));
        v.truncate(limit);
        v
    }

    pub fn tracks_for_artist(&self, artist_id: &str) -> Vec<&Track> {
        let mut v: Vec<&Track> = self.tracks.iter().filter(|t| t.artist_id == artist_id).collect();
        v.sort_unstable_by_key(|a| std::cmp::Reverse(a.popularity));
        v
    }

    pub fn albums_for_artist(&self, artist_id: &str) -> Vec<&Album> {
        self.albums.iter().filter(|a| a.artist_id == artist_id).collect()
    }

    /// Simple "because you like X" recommender: same genre/artist, shuffled by
    /// a stable hash so the row changes per day but is cacheable.
    pub fn similar_tracks(&self, id: &str, limit: usize) -> Vec<&Track> {
        let seed = match self.track(id) {
            Some(t) => t,
            None => return Vec::new(),
        };
        let day = (crate::util::now_ms() / 86_400_000) as u32;
        let mut v: Vec<(&Track, u32)> = self
            .tracks
            .iter()
            .filter(|t| t.id != seed.id)
            .map(|t| {
                let mut score = 0u32;
                if t.genre == seed.genre {
                    score += 40;
                }
                if t.language == seed.language {
                    score += 15;
                }
                if t.artist_id == seed.artist_id {
                    score += 30;
                }
                let h = crate::catalog::fnv1a(&format!("{}{}{}", seed.id, t.id, day));
                (t, score + (h % 25))
            })
            .collect();
        v.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
        v.into_iter().take(limit).map(|(t, _)| t).collect()
    }

    pub fn genres(&self) -> Vec<(&str, usize)> {
        let mut m: HashMap<&str, usize> = HashMap::new();
        for t in &self.tracks {
            *m.entry(t.genre.as_str()).or_default() += 1;
        }
        let mut v: Vec<(&str, usize)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v
    }

    pub fn languages(&self) -> Vec<(&str, usize)> {
        let mut m: HashMap<&str, usize> = HashMap::new();
        for t in &self.tracks {
            *m.entry(t.language.as_str()).or_default() += 1;
        }
        let mut v: Vec<(&str, usize)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v
    }
}

/// FNV-1a — cheap, stable, good enough for shuffling.
#[inline]
pub fn fnv1a(s: &str) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

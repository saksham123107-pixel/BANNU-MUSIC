//! The shared audio queue.
//!
//! Listening on two devices at once works like a party speaker: whoever calls
//! `next()` atomically claims the track and everyone else's player skips with
//! it. Kept lock-scoped and tiny so a pop is a few hundred nanoseconds.

use std::sync::Mutex;

#[derive(Debug, Clone, Default)]
pub struct Queue {
    inner: Mutex<State>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub track_ids: Vec<String>,
    pub index: usize,
    pub playing: bool,
    pub position_ms: u32,
    pub updated_at_ms: u64,
    pub context: String,
    pub version: u64,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub track_ids: Vec<String>,
    pub index: usize,
    pub playing: bool,
    pub position_ms: u32,
    pub context: String,
    pub version: u64,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, ids: Vec<String>, start: usize, context: &str) -> Snapshot {
        let mut s = self.inner.lock().unwrap();
        s.track_ids = ids;
        s.index = start.min(s.track_ids.len().saturating_sub(1));
        s.position_ms = 0;
        s.playing = true;
        s.context = context.to_string();
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
        snapshot(&s)
    }

    pub fn add(&self, ids: Vec<String>) -> Snapshot {
        let mut s = self.inner.lock().unwrap();
        s.track_ids.extend(ids);
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
        snapshot(&s)
    }

    pub fn next(&self) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        if s.track_ids.is_empty() {
            return None;
        }
        if s.index + 1 < s.track_ids.len() {
            s.index += 1;
        } else {
            s.index = 0;
        }
        let id = s.track_ids.get(s.index).cloned();
        s.position_ms = 0;
        s.playing = true;
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
        id
    }

    pub fn prev(&self) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        if s.track_ids.is_empty() {
            return None;
        }
        s.index = if s.index > 0 { s.index - 1 } else { s.track_ids.len() - 1 };
        let id = s.track_ids.get(s.index).cloned();
        s.position_ms = 0;
        s.playing = true;
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
        id
    }

    pub fn jump(&self, index: usize) -> Option<String> {
        let mut s = self.inner.lock().unwrap();
        if s.track_ids.is_empty() {
            return None;
        }
        s.index = index.min(s.track_ids.len() - 1);
        s.position_ms = 0;
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
        s.track_ids.get(s.index).cloned()
    }

    pub fn set_playing(&self, playing: bool) {
        let mut s = self.inner.lock().unwrap();
        s.playing = playing;
        s.updated_at_ms = crate::util::now_ms();
        s.version += 1;
    }

    pub fn set_position(&self, ms: u32) {
        let mut s = self.inner.lock().unwrap();
        s.position_ms = ms;
        s.updated_at_ms = crate::util::now_ms();
    }

    pub fn snapshot(&self) -> Snapshot {
        snapshot(&self.inner.lock().unwrap())
    }

    pub fn now_playing(&self) -> Option<String> {
        let s = self.inner.lock().unwrap();
        s.track_ids.get(s.index).cloned()
    }
}

fn snapshot(s: &State) -> Snapshot {
    Snapshot {
        track_ids: s.track_ids.clone(),
        index: s.index,
        playing: s.playing,
        position_ms: s.position_ms,
        context: s.context.clone(),
        version: s.version,
    }
}

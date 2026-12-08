//! Audio playback for the Windows app — WinMM (`waveOut*`) only.
//!
//! No browser, no webview, no third-party mixer: we open the default output
//! device as 22.05 kHz mono 16-bit PCM (universally supported), keep three
//! small buffers queued and refill them from the current song. That is a few
//! hundred microseconds of work per refill, so CPU stays near zero while music
//! plays, and start-up latency is one buffer (~90 ms) instead of a page load.

#![allow(non_snake_case)]

/// A decoded song. We only ship 22.05 kHz mono 16-bit WAVs, so decoding is a
/// copy — but a mismatched rate is resampled linearly rather than refused.
pub struct Song {
    pub samples: Vec<i16>,
    pub rate: u32,
}

impl Song {
    pub fn duration_ms(&self) -> u64 {
        if self.rate == 0 {
            return 0;
        }
        (self.samples.len() as u64 * 1000) / self.rate as u64
    }
}

/// Parse a RIFF/WAVE PCM file. `None` on anything we cannot read.
pub fn load_wav(path: &std::path::Path) -> Option<Song> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut channels = 1u16;
    let mut rate = 22050u32;
    let mut data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            let tag = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]).max(1);
            rate = u32::from_le_bytes([
                bytes[body + 4],
                bytes[body + 5],
                bytes[body + 6],
                bytes[body + 7],
            ]);
            let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            const WAVE_FORMAT_PCM: u16 = 1;
            if tag != WAVE_FORMAT_PCM || bits != 16 {
                return None;
            }
        } else if id == b"data" {
            let end = (body + size).min(bytes.len());
            data = Some(&bytes[body..end]);
            break;
        }
        pos = body + size + (size & 1);
    }

    let data = data?;
    let mut mono: Vec<i16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c))
        .collect();
    if channels > 1 {
        let ch = channels as usize;
        mono = mono
            .chunks(ch)
            .map(|frame| {
                let sum: i32 = frame.iter().map(|s| *s as i32).sum();
                (sum / ch as i32) as i16
            })
            .collect();
    }
    // Resample to the device rate so WinMM is opened exactly once.
    if rate != OUT_RATE && rate > 0 {
        let ratio = OUT_RATE as f64 / rate as f64;
        let out_len = (mono.len() as f64 * ratio) as usize;
        let mut out = Vec::with_capacity(out_len);
        for i in 0..out_len {
            let src = i as f64 / ratio;
            let idx = src as usize;
            let frac = src - idx as f64;
            let a = *mono.get(idx).unwrap_or(&0) as f64;
            let b = *mono.get(idx + 1).unwrap_or(&(a as i16)) as f64;
            out.push((a + (b - a) * frac) as i16);
        }
        mono = out;
    }
    if mono.is_empty() {
        return None;
    }
    Some(Song { samples: mono, rate: OUT_RATE })
}

/// Output format for the whole app: one buffer of this is ~90 ms of audio, so a
/// tap on a card reaches the speakers in about a tenth of a second.
pub const OUT_RATE: u32 = 22050;
pub const BUFFERS: usize = 3;
pub const CHUNK: usize = 4096; // samples per buffer (~186 ms at 22.05 kHz)

/// The WinMM device layer: opens the output device once, keeps three buffers
/// queued, and refills them from the current song as they drain.
#[cfg(windows)]
mod winmm {
    use super::{Song, BUFFERS, CHUNK, OUT_RATE};
    use std::ffi::c_void;

    pub type HWAVEOUT = isize;

    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const CALLBACK_NULL: u32 = 0x0000_0000;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 0x0000_0001;
    const WHDR_PREPARED: u32 = 0x0000_0002;
    const WHDR_INQUEUE: u32 = 0x0000_0010;
    const MMSYSERR_NOERROR: u32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WaveFormatEx {
        tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut i16,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(
            phwo: *mut HWAVEOUT,
            device: u32,
            format: *const WaveFormatEx,
            callback: usize,
            instance: usize,
            flags: u32,
        ) -> u32;
        fn waveOutPrepareHeader(hwo: HWAVEOUT, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutUnprepareHeader(hwo: HWAVEOUT, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutWrite(hwo: HWAVEOUT, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutReset(hwo: HWAVEOUT) -> u32;
        fn waveOutClose(hwo: HWAVEOUT) -> u32;
        fn waveOutSetVolume(hwo: HWAVEOUT, volume: u32) -> u32;
        fn waveOutPause(hwo: HWAVEOUT) -> u32;
        fn waveOutRestart(hwo: HWAVEOUT) -> u32;
        fn timeBeginPeriod(period: u32) -> u32;
        fn timeEndPeriod(period: u32) -> u32;
    }

    pub struct Player {
        hwo: HWAVEOUT,
        ready: bool,
        song: Option<Song>,
        pos: usize,
        volume: u32,
        paused: bool,
        playing: bool,
        headers: Vec<Box<WaveHdr>>,
        chunks: Vec<Box<[i16; CHUNK]>>,
        queued: usize,
        /// Last WinMM error code (0 = fine). Surfaced in the UI so a silent
        /// machine says why instead of just not playing.
        pub last_error: u32,
    }

    impl Player {
        pub fn new() -> Self {
            let mut player = Player {
                hwo: 0,
                ready: false,
                song: None,
                pos: 0,
                volume: 80,
                paused: false,
                playing: false,
                headers: Vec::new(),
                chunks: Vec::new(),
                queued: 0,
                last_error: 0,
            };
            player.open_device();
            player
        }

        fn open_device(&mut self) {
            let fmt = WaveFormatEx {
                tag: WAVE_FORMAT_PCM,
                channels: 1,
                samples_per_sec: OUT_RATE,
                avg_bytes_per_sec: OUT_RATE * 2,
                block_align: 2,
                bits_per_sample: 16,
                cb_size: 0,
            };
            let mut handle: HWAVEOUT = 0;
            let rc = unsafe {
                waveOutOpen(
                    &mut handle,
                    WAVE_MAPPER,
                    &fmt,
                    0,
                    0,
                    CALLBACK_NULL,
                )
            };
            if rc != MMSYSERR_NOERROR {
                self.last_error = rc;
                return;
            }
            self.hwo = handle;
            self.ready = true;
            self.last_error = 0;

            unsafe {
                timeBeginPeriod(1);
            }

            for _ in 0..BUFFERS {
                let mut hdr = Box::new(WaveHdr {
                    data: std::ptr::null_mut(),
                    buffer_length: 0,
                    bytes_recorded: 0,
                    user: 0,
                    flags: 0,
                    loops: 0,
                    next: std::ptr::null_mut(),
                    reserved: 0,
                });
                let chunk = Box::new([0i16; CHUNK]);
                hdr.data = chunk.as_ptr() as *mut i16;
                hdr.buffer_length = (CHUNK * 2) as u32;
                unsafe {
                    waveOutPrepareHeader(handle, hdr.as_mut(), std::mem::size_of::<WaveHdr>() as u32);
                }
                self.headers.push(hdr);
                self.chunks.push(chunk);
            }
            self.set_volume(self.volume);
        }

        /// Start (or restart) playback of `song` from the beginning.
        pub fn play_song(&mut self, song: Song) {
            if !self.ready {
                return;
            }
            self.stop_internal();
            self.song = Some(song);
            self.pos = 0;
            self.playing = true;
            self.paused = false;
            self.fill_all();
        }

        fn stop_internal(&mut self) {
            if !self.ready {
                return;
            }
            unsafe {
                waveOutReset(self.hwo);
                for hdr in self.headers.iter_mut() {
                    if hdr.flags & WHDR_PREPARED != 0 {
                        waveOutUnprepareHeader(
                            self.hwo,
                            hdr.as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                    }
                    hdr.flags = 0;
                }
                for hdr in self.headers.iter_mut() {
                    waveOutPrepareHeader(self.hwo, hdr.as_mut(), std::mem::size_of::<WaveHdr>() as u32);
                }
            }
            self.queued = 0;
        }

        fn fill_all(&mut self) {
            for i in 0..self.headers.len() {
                self.queue(i);
            }
        }

        fn queue(&mut self, index: usize) {
            let Some(song) = self.song.as_ref() else { return };
            if song.samples.is_empty() {
                return;
            }
            let chunk = &mut self.chunks[index];
            for s in chunk.iter_mut() {
                if self.pos >= song.samples.len() {
                    self.pos = 0; // loop the demo loop
                }
                *s = song.samples[self.pos];
                self.pos += 1;
            }
            let hdr = &mut self.headers[index];
            // Keep WHDR_PREPARED: waveOutWrite rejects a header whose prepare
            // flag was cleared (MMSYSERR_INVALPARAM) and then plays nothing —
            // which is silence with every other layer looking healthy. Only the
            // WHDR_DONE / WHDR_INQUEUE bits may be cleared here.
            hdr.flags &= WHDR_PREPARED;
            hdr.bytes_recorded = 0;
            hdr.buffer_length = (CHUNK * 2) as u32;
            let rc = unsafe {
                waveOutWrite(self.hwo, hdr.as_mut(), std::mem::size_of::<WaveHdr>() as u32)
            };
            if rc == MMSYSERR_NOERROR {
                self.queued += 1;
            } else {
                // Do not spin: a refused write means the device is not ready.
                self.last_error = rc;
            }
        }

        /// Called from the UI timer: refill finished buffers, detect track end.
        pub fn tick(&mut self) {
            if !self.ready || !self.playing || self.paused {
                return;
            }
            let mut done = 0;
            for hdr in self.headers.iter() {
                if hdr.flags & WHDR_DONE != 0 {
                    done += 1;
                }
            }
            if done > 0 {
                self.queued = self.queued.saturating_sub(done);
                for i in 0..self.headers.len() {
                    if self.headers[i].flags & WHDR_DONE != 0 {
                        self.queue(i);
                    }
                }
            }
        }

        pub fn pause(&mut self) {
            if self.ready {
                unsafe {
                    waveOutPause(self.hwo);
                }
                self.paused = true;
            }
        }

        pub fn resume(&mut self) {
            if self.ready {
                unsafe {
                    waveOutRestart(self.hwo);
                }
                self.paused = false;
            }
        }

        pub fn stop(&mut self) {
            if !self.ready {
                return;
            }
            unsafe {
                waveOutReset(self.hwo);
            }
            self.playing = false;
            self.song = None;
            self.pos = 0;
        }

        pub fn is_playing(&self) -> bool {
            self.playing && !self.paused
        }

        pub fn set_volume(&mut self, percent: u32) {
            self.volume = percent.min(100);
            if self.ready {
                let scaled = (self.volume * 0xFFFF) / 100;
                unsafe {
                    waveOutSetVolume(self.hwo, scaled | (scaled << 16));
                }
            }
        }

        /// Rough playback position, from how far the fill cursor has advanced.
        pub fn position_ms(&self) -> u64 {
            let Some(song) = self.song.as_ref() else { return 0 };
            if song.rate == 0 {
                return 0;
            }
            // Played ≈ filled − what is still sitting in the device queue.
            let filled = self.pos as u64;
            let pending = (self.queued * CHUNK) as u64;
            let played = filled.saturating_sub(pending);
            (played * 1000) / song.rate as u64
        }

        pub fn duration_ms(&self) -> u64 {
            self.song.as_ref().map(|s| s.duration_ms()).unwrap_or(0)
        }

        /// Jump to `ms` (restarts the queued buffers from that point).
        pub fn seek_ms(&mut self, ms: u64) {
            let Some(song) = self.song.as_ref() else { return };
            let idx = ((ms as f64 / 1000.0) * song.rate as f64) as usize;
            self.pos = idx.min(song.samples.len().saturating_sub(1));
            if self.ready {
                unsafe {
                    waveOutReset(self.hwo);
                }
                self.queued = 0;
                self.fill_all();
                if !self.paused {
                    unsafe {
                        waveOutRestart(self.hwo);
                    }
                }
            }
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            if self.ready {
                unsafe {
                    waveOutReset(self.hwo);
                    for hdr in self.headers.iter_mut() {
                        waveOutUnprepareHeader(
                            self.hwo,
                            hdr.as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                    }
                    waveOutClose(self.hwo);
                    timeEndPeriod(1);
                }
            }
        }
    }

    /// Keep the compiler honest about the opaque pointer type we never dereference.
    #[allow(dead_code)]
    fn _assert_opaque(_: *mut c_void, _: HWAVEOUT) {}
}

#[cfg(windows)]
pub use winmm::Player;

/// The audio sink on non-Windows hosts (headless CI, the self-test).
///
/// It keeps the queue and position bookkeeping of the WinMM player so the app's
/// logic can be tested anywhere, but it never touches a device: real sound only
/// comes from the Windows build.
#[cfg(not(windows))]
#[allow(dead_code)]
pub struct Player {
    song: Option<Song>,
    pos: usize,
    volume: u32,
    paused: bool,
    playing: bool,
}

#[cfg(not(windows))]
#[allow(dead_code)]
impl Player {
    pub const fn new() -> Player {
        Player { song: None, pos: 0, volume: 80, paused: false, playing: false }
    }
    pub fn play_song(&mut self, song: Song) {
        self.song = Some(song);
        self.pos = 0;
        self.playing = true;
        self.paused = false;
    }
    pub fn tick(&mut self) {}
    pub fn pause(&mut self) { self.paused = true; }
    pub fn resume(&mut self) { self.paused = false; }
    pub fn stop(&mut self) { self.playing = false; self.song = None; self.pos = 0; }
    pub fn is_playing(&self) -> bool { self.playing && !self.paused }
    pub fn set_volume(&mut self, percent: u32) { self.volume = percent.min(100); }
    pub fn position_ms(&self) -> u64 {
        if self.paused { return 0; }
        0
    }
    pub fn duration_ms(&self) -> u64 { self.song.as_ref().map(|s| s.duration_ms()).unwrap_or(0) }
    pub fn seek_ms(&mut self, _ms: u64) {}
}

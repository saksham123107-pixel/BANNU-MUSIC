/**
 * The playback engine.
 *
 * One `<audio>` element plays; a second one pre-loads the next track so the
 * transition has no dead air (true gapless needs gapless-encoded files, so this
 * is "as close as the platform allows" rather than a promise).
 *
 * Rules it enforces:
 *  - nothing plays until the Rust core returns a real URL (`resolveTrack`);
 *  - a track marked `unavailable` is never queued as if it were playable;
 *  - a broken stream reports an error and advances, instead of looking stuck;
 *  - the queue, position and mode survive a restart.
 */
import { api } from "../lib/ipc";
import type { AudioKind, RepeatMode, Track } from "../lib/types";
import { toPlayableUrl } from "../lib/format";

export interface PlayerSnapshot {
  track: Track | null;
  queue: Track[];
  index: number;
  playing: boolean;
  loading: boolean;
  currentMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  kind: AudioKind | null;
  error: string | null;
  buffered: number;
  /** Scheme+host of the last stream URL, for the diagnostics readout. */
  streamOrigin: string | null;
}

const STORAGE_KEY = "bannu.player.v1";
const MAX_CONSECUTIVE_ERRORS = 3;

type Listener = (snap: PlayerSnapshot) => void;

class Player {
  private audio: HTMLAudioElement;
  private preload: HTMLAudioElement;
  private queue: Track[] = [];
  private order: number[] = [];
  private index = -1;
  private playing = false;
  private loading = false;
  private currentMs = 0;
  private durationMs = 0;
  private volume = 0.9;
  private muted = false;
  private shuffle = false;
  private repeat: RepeatMode = "off";
  private kind: AudioKind | null = null;
  private error: string | null = null;
  private buffered = 0;
  private listeners = new Set<Listener>();
  private consecutiveErrors = 0;
  private playedMs = 0;
  private recorded = false;
  private preloadedUrl: string | null = null;
  private lastPositionUpdate = 0;
  private preloadedIndex: number | null = null;
  /** Last URL handed to the media element, for the diagnostics readout. */
  private lastResolvedUrl: string | null = null;

  constructor() {
    this.audio = new Audio();
    this.audio.preload = "auto";
    this.audio.volume = this.volume;
    this.preload = new Audio();
    this.preload.preload = "auto";
    this.preload.volume = 0;
    this.wire(this.audio, true);
    this.restore();
  }

  // ── subscription ──────────────────────────────────────────────────────
  subscribe(fn: Listener): () => void {
    this.listeners.add(fn);
    fn(this.snapshot());
    return () => this.listeners.delete(fn);
  }

  /**
   * Reduce a stream URL to `<scheme>://<host>/<first segment>`.
   *
   * The full URL is a signed/CDN link that changes constantly and is long; the
   * origin plus the first path segment is what distinguishes a broken scheme
   * (`justmusic://` vs `http://justmusic.localhost`) from a provider problem,
   * which is the whole point of showing it.
   */
  private streamOriginOf(url: string | null): string | null {
    if (!url) return null;
    try {
      const u = new URL(url);
      const first = u.pathname.split("/").filter(Boolean)[0] ?? "";
      return `${u.protocol}//${u.host}/${first}`;
    } catch {
      return url.slice(0, 40);
    }
  }

  private emit(): void {
    const snap = this.snapshot();
    this.listeners.forEach((fn) => fn(snap));
  }

  snapshot(): PlayerSnapshot {
    return {
      track: this.queue[this.index] ?? null,
      queue: this.queue,
      index: this.index,
      playing: this.playing,
      loading: this.loading,
      currentMs: this.currentMs,
      durationMs: this.durationMs,
      volume: this.volume,
      muted: this.muted,
      shuffle: this.shuffle,
      repeat: this.repeat,
      kind: this.kind,
      error: this.error,
      buffered: this.buffered,
      streamOrigin: this.streamOriginOf(this.lastResolvedUrl),
    };
  }

  // ── media element wiring ──────────────────────────────────────────────
  private wire(el: HTMLAudioElement, primary: boolean): void {
    if (!primary) return;

    el.addEventListener("timeupdate", () => {
      this.currentMs = el.currentTime * 1000;
      if (this.playing) this.playedMs = this.currentMs;
      this.updatePositionState();
      this.emit();
    });
    el.addEventListener("durationchange", () => {
      this.durationMs = Number.isFinite(el.duration) ? el.duration * 1000 : 0;
      this.emit();
    });
    el.addEventListener("progress", () => {
      if (el.buffered.length > 0 && el.duration > 0) {
        this.buffered = (el.buffered.end(el.buffered.length - 1) / el.duration) * 100;
        this.emit();
      }
    });
    el.addEventListener("waiting", () => {
      this.loading = true;
      this.emit();
    });
    el.addEventListener("playing", () => {
      this.playing = true;
      this.loading = false;
      this.error = null;
      this.emit();
      this.pushMediaState();
    });
    el.addEventListener("pause", () => {
      this.playing = false;
      this.emit();
      this.pushMediaState();
    });
    el.addEventListener("ended", () => {
      this.finishTrack();
    });
    el.addEventListener("error", () => {
      this.handleStreamError();
    });
  }

  /**
   * Publish playback state to the OS through the Media Session API.
   *
   * This is what makes hardware media keys, the Windows volume-flyout "now
   * playing" panel, the Android lock-screen controls and Bluetooth buttons work.
   * It is the platform integration point for a webview-rendered app, and it is
   * supported by WebView2 on Windows and the Android System WebView.
   */
  private pushMediaState(): void {
    const track = this.queue[this.index];
    if (!track) return;
    if (!("mediaSession" in navigator)) return;
    const ms = navigator.mediaSession;

    if (ms.metadata?.title !== track.title || ms.metadata?.artist !== track.artist) {
      try {
        ms.metadata = new MediaMetadata({
          title: track.title,
          artist: track.artist,
          album: track.album || undefined,
          artwork: track.artwork && !track.artwork.startsWith("localart:")
            ? [{ src: track.artwork, sizes: "512x512", type: "image/jpeg" }]
            : [],
        });
      } catch {
        /* metadata is optional */
      }
      ms.setActionHandler("play", () => void this.toggle());
      ms.setActionHandler("pause", () => void this.toggle());
      ms.setActionHandler("nexttrack", () => void this.next());
      ms.setActionHandler("previoustrack", () => void this.previous());
      ms.setActionHandler("seekbackward", () => this.seek(this.currentMs - 10_000));
      ms.setActionHandler("seekforward", () => this.seek(this.currentMs + 10_000));
      ms.setActionHandler("seekto", (details) => {
        if (typeof details.seekTime === "number") this.seek(details.seekTime * 1000);
      });
    }
    ms.playbackState = this.playing ? "playing" : "paused";
  }

  /** Keep the OS scrubber in sync (throttled: the API rejects chatty updates). */
  private updatePositionState(): void {
    const now = performance.now();
    if (now - this.lastPositionUpdate < 1000) return;
    this.lastPositionUpdate = now;
    if (!("mediaSession" in navigator) || typeof navigator.mediaSession.setPositionState !== "function") return;
    const dur = Number.isFinite(this.audio.duration) ? this.audio.duration : 0;
    if (dur <= 0) return;
    try {
      navigator.mediaSession.setPositionState({
        duration: dur,
        position: Math.min(this.audio.currentTime, dur),
        playbackRate: this.audio.playbackRate || 1,
      });
    } catch {
      /* some runtimes reject very short durations */
    }
  }

  // ── loading a track ───────────────────────────────────────────────────
  private async load(index: number, autoplay: boolean): Promise<void> {
    const track = this.queue[index];
    if (!track) return;
    this.index = index;
    this.error = null;
    this.loading = true;
    this.currentMs = 0;
    this.durationMs = track.durationMs || 0;
    this.playedMs = 0;
    this.recorded = false;
    this.buffered = 0;
    this.emit();

    if (track.audio === "unavailable") {
      this.loading = false;
      this.error = track.reason ?? `${track.title} cannot be streamed from any connected provider`;
      this.playing = false;
      this.emit();
      return;
    }

    try {
      const resolved = await api.resolveStreamUrl(track);
      // If the user moved on while we were resolving, drop this result.
      if (this.queue[this.index]?.id !== track.id) return;
      this.kind = resolved.kind;
      const url = toPlayableUrl(resolved.url);
      // Kept for the diagnostic surface: when a stream fails, the URL shape is
      // the first thing worth seeing (scheme, host, path width), and it is not
      // recoverable from a MediaError.
      this.lastResolvedUrl = url;
      this.audio.src = url;
      this.audio.load();
      if (autoplay) {
        await this.audio.play();
        this.playing = true;
      }
      this.loading = false;
      this.emit();
      this.preloadNext();
    } catch (err) {
      this.loading = false;
      this.playing = false;
      // Media element rejections read like "Failed to load because no supported
      // source was found" — useless to a listener. Report it in their terms.
      this.error = this.describePlaybackError(err);
      this.emit();
    }
  }

  /** Turns a raw media/network rejection into a sentence a listener can act on. */
  private describePlaybackError(err: unknown): string {
    const track = this.queue[this.index];
    const name = track?.title ?? "this track";
    const raw = err instanceof Error ? err.message : String(err);
    if (/no supported source|not supported|MEDIA_ERR_SRC_NOT_SUPPORTED/i.test(raw)) {
      return `Could not stream "${name}" — the source may be region-locked or offline`;
    }
    if (/abort/i.test(raw)) return `Playback of "${name}" was interrupted`;
    return `Playback failed for "${name}"`;
  }

  /** Warm the next track's URL so pressing "next" starts immediately. */
  private async preloadNext(): Promise<void> {
    const next = this.peekNext();
    if (!next || next.audio === "unavailable") return;
    if (this.preloadedIndex === this.order.indexOf(this.index) + 1 && this.preloadedUrl) return;
    const orderPos = this.orderPosOf(this.index);
    const nextPos = orderPos >= 0 ? orderPos + 1 : -1;
    if (nextPos < 0 || nextPos >= this.order.length) return;
    this.preloadedIndex = nextPos;
    try {
      const resolved = await api.resolveStreamUrl(next);
      this.preload.src = toPlayableUrl(resolved.url);
      this.preload.load();
      this.preloadedUrl = resolved.url;
    } catch {
      this.preloadedUrl = null;
    }
  }

  private orderPosOf(queueIndex: number): number {
    return this.order.indexOf(queueIndex);
  }

  // ── transport ─────────────────────────────────────────────────────────
  async playQueue(tracks: Track[], startIndex = 0, opts?: { shuffle?: boolean }): Promise<void> {
    const playable = tracks.filter((t) => t.audio !== "unavailable" || tracks.length === 1);
    if (playable.length === 0) {
      this.error = "Nothing in this list can be streamed right now";
      this.emit();
      return;
    }
    // Map start index onto the filtered list.
    const startTrack = tracks[startIndex];
    this.queue = playable;
    this.order = this.buildOrder(playable.length, opts?.shuffle ?? this.shuffle);
    const target = Math.max(0, this.order.indexOf(playable.findIndex((t) => t.id === startTrack?.id)));
    this.index = this.order[target >= 0 ? target : 0] ?? 0;
    await this.load(this.index, true);
    this.persist();
  }

  async playTrack(track: Track, context?: Track[]): Promise<void> {
    const list = context && context.length > 0 ? context : [track];
    const idx = Math.max(0, list.findIndex((t) => t.id === track.id));
    await this.playQueue(list, idx);
  }

  async toggle(): Promise<void> {
    if (!this.queue[this.index]) return;
    if (this.audio.src === "") {
      await this.load(this.index, true);
      return;
    }
    if (this.audio.paused) {
      try {
        await this.audio.play();
      } catch (err) {
        // A pause/teardown in flight aborts play() — not worth reporting.
        if (!(err instanceof Error) || !/abort/i.test(err.message)) {
          this.error = this.describePlaybackError(err);
          this.emit();
        }
      }
    } else {
      this.audio.pause();
    }
  }

  async next(userInitiated = true): Promise<void> {
    const pos = this.orderPosOf(this.index);
    if (pos < 0) return;
    if (pos + 1 >= this.order.length) {
      if (this.repeat === "all") {
        this.index = this.order[0];
        await this.load(this.index, true);
      } else if (userInitiated) {
        // Manual "next" on the last track restarts from the top of the queue.
        this.index = this.order[0];
        await this.load(this.index, true);
      } else {
        this.playing = false;
        this.audio.pause();
        this.emit();
      }
      return;
    }
    this.index = this.order[pos + 1];
    await this.load(this.index, true);
    this.persist();
  }

  async previous(): Promise<void> {
    // Standard behaviour: restart the song if we are past 3 seconds.
    if (this.audio.currentTime > 3) {
      this.audio.currentTime = 0;
      return;
    }
    const pos = this.orderPosOf(this.index);
    if (pos <= 0) {
      this.audio.currentTime = 0;
      return;
    }
    this.index = this.order[pos - 1];
    await this.load(this.index, true);
    this.persist();
  }

  seek(ms: number): void {
    if (!Number.isFinite(this.audio.duration)) return;
    this.audio.currentTime = Math.max(0, Math.min(ms / 1000, this.audio.duration));
    this.currentMs = this.audio.currentTime * 1000;
    this.emit();
    this.persist();
  }

  setVolume(v: number): void {
    this.volume = Math.max(0, Math.min(1, v));
    this.audio.volume = this.volume;
    this.muted = this.volume === 0;
    this.audio.muted = false;
    this.emit();
    this.persist();
  }

  toggleMute(): void {
    this.audio.muted = !this.audio.muted;
    this.muted = this.audio.muted;
    this.emit();
    this.persist();
  }

  setShuffle(on: boolean): void {
    this.shuffle = on;
    const current = this.index;
    this.order = this.buildOrder(this.queue.length, on);
    // Keep the currently-playing track at its position in the new order.
    const pos = this.order.indexOf(current);
    if (pos > 0) {
      this.order.splice(pos, 1);
      this.order.unshift(current);
    } else if (pos < 0 && current >= 0) {
      this.order.unshift(current);
    }
    this.emit();
    this.persist();
  }

  cycleRepeat(): void {
    this.repeat = this.repeat === "off" ? "all" : this.repeat === "all" ? "one" : "off";
    this.emit();
    this.persist();
  }

  setQueue(tracks: Track[], startIndex = 0): void {
    void this.playQueue(tracks, startIndex);
  }

  enqueue(track: Track): void {
    if (this.queue.some((t) => t.id === track.id)) {
      // Already present: jump to it rather than duplicating.
      const i = this.queue.findIndex((t) => t.id === track.id);
      if (i === this.index) void this.toggle();
      else {
        this.index = i;
        void this.load(i, true);
      }
      return;
    }
    this.queue.push(track);
    this.order.push(this.queue.length - 1);
    this.emit();
    this.persist();
  }

  playNextUp(track: Track): void {
    const pos = this.orderPosOf(this.index);
    this.queue.push(track);
    const newIndex = this.queue.length - 1;
    this.order.splice(pos + 1, 0, newIndex);
    this.emit();
    this.persist();
  }

  removeFromQueue(index: number): void {
    if (index === this.index) {
      void this.next(true);
    }
    this.queue.splice(index, 1);
    this.order = this.order
      .filter((i) => i !== index)
      .map((i) => (i > index ? i - 1 : i));
    if (this.index > index) this.index -= 1;
    this.emit();
    this.persist();
  }

  clearQueue(): void {
    this.audio.pause();
    this.audio.removeAttribute("src");
    this.queue = [];
    this.order = [];
    this.index = -1;
    this.playing = false;
    this.currentMs = 0;
    this.durationMs = 0;
    this.error = null;
    this.emit();
    this.persist();
  }

  private peekNext(): Track | null {
    const pos = this.orderPosOf(this.index);
    if (pos < 0 || pos + 1 >= this.order.length) return null;
    return this.queue[this.order[pos + 1]] ?? null;
  }

  private buildOrder(length: number, shuffle: boolean): number[] {
    const idx = Array.from({ length }, (_, i) => i);
    if (!shuffle) return idx;
    for (let i = idx.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [idx[i], idx[j]] = [idx[j], idx[i]];
    }
    return idx;
  }

  private finishTrack(): void {
    const track = this.queue[this.index];
    if (track) this.recordPlay(track);
    if (this.repeat === "one") {
      this.audio.currentTime = 0;
      void this.audio.play();
      return;
    }
    void this.next(false);
  }

  private handleStreamError(): void {
    const track = this.queue[this.index];
    this.loading = false;
    this.playing = false;
    this.consecutiveErrors += 1;
    // MediaError codes are the only diagnostic the element gives us, and they
    // mean very different things:
    //   1 ABORTED, 2 NETWORK, 3 DECODE, 4 SRC_NOT_SUPPORTED.
    // Blaming "region-locked or offline" for all of them (as this did) sent the
    // user chasing a network problem when code 4 usually means the URL itself
    // never reached a server. Say what each code actually means.
    const code = this.audio.error?.code;
    const name = track?.title ?? "this track";
    if (code === 2) {
      this.error = `Network error while streaming "${name}" — check your connection`;
    } else if (code === 3) {
      this.error = `"${name}" could not be decoded — the file may be corrupt`;
    } else if (code === 4) {
      this.error = `Could not load "${name}" — the audio source was rejected`;
    } else {
      this.error = `Playback of "${name}" was interrupted`;
    }
    this.emit();
    // Do not silently swallow the failure: surface it, then try the next track
    // a bounded number of times so one dead stream does not end the session.
    if (this.consecutiveErrors < MAX_CONSECUTIVE_ERRORS && this.nextExists()) {
      setTimeout(() => void this.next(false), 1200);
    }
  }

  private nextExists(): boolean {
    const pos = this.orderPosOf(this.index);
    return pos >= 0 && (pos + 1 < this.order.length || this.repeat === "all");
  }

  private recordPlay(track: Track): void {
    if (this.recorded) return;
    this.recorded = true;
    void api.recordPlay(track, Math.round(this.playedMs)).catch(() => {
      /* history is best-effort */
    });
  }

  // ── persistence ───────────────────────────────────────────────────────
  private persist(): void {
    const track = this.queue[this.index];
    const state = {
      queue: this.queue,
      index: this.index,
      order: this.order,
      position: this.currentMs,
      volume: this.volume,
      muted: this.muted,
      shuffle: this.shuffle,
      repeat: this.repeat,
      trackId: track?.id ?? null,
    };
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      /* storage full or disabled — playback still works */
    }
  }

  /** Restore the queue and position from the last session, but stay paused. */
  private restore(): void {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const s = JSON.parse(raw) as {
        queue?: Track[];
        index?: number;
        order?: number[];
        position?: number;
        volume?: number;
        muted?: boolean;
        shuffle?: boolean;
        repeat?: RepeatMode;
      };
      if (Array.isArray(s.queue) && s.queue.length > 0) {
        this.queue = s.queue;
        this.order = Array.isArray(s.order) && s.order.length === s.queue.length
          ? s.order
          : this.buildOrder(s.queue.length, false);
        this.index = typeof s.index === "number" ? s.index : 0;
        this.currentMs = typeof s.position === "number" ? s.position : 0;
        this.durationMs = this.queue[this.index]?.durationMs ?? 0;
      }
      if (typeof s.volume === "number") this.volume = s.volume;
      if (typeof s.muted === "boolean") this.muted = s.muted;
      if (typeof s.shuffle === "boolean") this.shuffle = s.shuffle;
      if (s.repeat === "all" || s.repeat === "one" || s.repeat === "off") this.repeat = s.repeat;
      this.audio.volume = this.volume;
      this.audio.muted = this.muted;
    } catch {
      /* corrupt state: start clean */
    }
  }

  /** Called on app start: resumes the last track paused at its old position. */
  async resumeLastSession(): Promise<void> {
    if (this.index < 0 || !this.queue[this.index]) return;
    const saved = this.currentMs;
    await this.load(this.index, false);
    if (saved > 0) this.seek(saved);
  }
}

export const player = new Player();

/** Application shell: navigation, the persistent player, full-screen player,
 * queue drawer, mobile mini-player and toasts. */
import { player, type PlayerSnapshot } from "../core/player";
import { h, escapeHtml, clamp } from "../lib/dom";
import { artworkFallback, formatTime } from "../lib/format";
import { icon } from "../lib/icons";
import { api } from "../lib/ipc";
import type { Track } from "../lib/types";
import { artBox, openTrackAddDialog, toast } from "../components/ui";
import { compactTrackRow } from "../components/tracklist";

export interface NavItem {
  id: string;
  label: string;
  icon: string;
}

export const DESKTOP_NAV: Array<{ section: string; items: NavItem[] }> = [
  {
    section: "Browse",
    items: [
      { id: "home", label: "Home", icon: "home" },
      { id: "explore", label: "Explore", icon: "compass" },
      { id: "search", label: "Search", icon: "search" },
      { id: "trending", label: "Trending", icon: "flame" },
      { id: "new", label: "New releases", icon: "sparkles" },
    ],
  },
  {
    section: "Your music",
    items: [
      { id: "library", label: "Music library", icon: "library" },
      { id: "liked", label: "Liked songs", icon: "heart" },
      { id: "recent", label: "Recently played", icon: "clock" },
      { id: "playlists", label: "Playlists", icon: "list" },
      { id: "artists", label: "Artists", icon: "mic" },
      { id: "albums", label: "Albums", icon: "disc" },
    ],
  },
  {
    section: "Local",
    items: [
      { id: "local", label: "Local music", icon: "folder" },
      { id: "downloads", label: "Downloads", icon: "download" },
    ],
  },
];

export const MOBILE_NAV: NavItem[] = [
  { id: "home", label: "Home", icon: "home" },
  { id: "explore", label: "Explore", icon: "compass" },
  { id: "search", label: "Search", icon: "search" },
  { id: "library", label: "Library", icon: "library" },
];

export class Shell {
  readonly sidebar: HTMLElement;
  readonly topbar: HTMLElement;
  readonly playerbar: HTMLElement;
  readonly bottomnav: HTMLElement;
  readonly miniplayer: HTMLElement;
  readonly fullplayer: HTMLElement;
  readonly queuePanel: HTMLElement;
  readonly scrollArea: HTMLElement;
  readonly searchInput: HTMLInputElement;
  private currentRoute = "home";
  private unsubscribe: (() => void) | null = null;
  private seekDragging = false;
  private lastFullTrackId: string | null = null;

  constructor(private navigate: (route: string, param?: string) => void) {
    // ── sidebar ────────────────────────────────────────────────────────
    this.sidebar = h("aside", { class: "sidebar", "aria-label": "Primary navigation" });
    const brand = h("div", { class: "brand" });
    brand.innerHTML = `<div class="brand-mark">${icon("music", 22)}</div>
      <div class="brand-text"><strong>BANNU</strong><span>Music</span></div>`;
    this.sidebar.append(brand);

    for (const group of DESKTOP_NAV) {
      this.sidebar.append(h("div", { class: "nav-label", text: group.section }));
      for (const item of group.items) {
        const btn = h("button", { class: "nav-item", "data-route": item.id });
        btn.innerHTML = `${icon(item.icon, 19)}<span>${item.label}</span>`;
        btn.addEventListener("click", () => this.navigate(item.id));
        this.sidebar.append(btn);
      }
    }

    const foot = h("div", { class: "sidebar-foot" });
    foot.append(
      h("div", { style: "display:flex;gap:8px;flex-direction:column" },
        this.settingsButton("Settings", "settings"),
        this.settingsButton("About", "info"),
      ),
    );
    foot.append(h("div", { text: "BANNU MUSIC 1.0", style: "margin-top:10px;opacity:.55" }));
    this.sidebar.append(foot);

    // ── top bar ────────────────────────────────────────────────────────
    this.topbar = h("header", { class: "topbar" });
    const back = h("button", { class: "icon-btn", title: "Back", "aria-label": "Back" });
    back.innerHTML = icon("chevronLeft", 18);
    back.addEventListener("click", () => history.back());
    const fwd = h("button", { class: "icon-btn", title: "Forward", "aria-label": "Forward" });
    fwd.innerHTML = icon("chevronRight", 18);
    fwd.addEventListener("click", () => history.forward());

    const searchbox = h("div", { class: "searchbox" });
    searchbox.innerHTML = icon("search", 17);
    this.searchInput = h("input", {
      type: "search",
      placeholder: "Songs, artists, albums…",
      "aria-label": "Search music",
      autocomplete: "off",
      spellcheck: "false",
    });
    this.searchInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        const q = this.searchInput.value.trim();
        if (q) this.navigate("search", q);
      }
      if (ev.key === "Escape") this.searchInput.value = "";
    });
    this.searchInput.addEventListener("focus", () => {
      if (this.currentRoute !== "search") this.navigate("search");
    });
    searchbox.append(this.searchInput);

    const queueBtn = h("button", { class: "icon-btn", title: "Queue", "aria-label": "Show queue" });
    queueBtn.innerHTML = icon("queue", 19);
    queueBtn.addEventListener("click", () => this.queuePanel.classList.toggle("open"));

    this.topbar.append(back, fwd, h("div", { class: "topbar-spacer" }), searchbox, queueBtn);

    // ── scroll area ────────────────────────────────────────────────────
    this.scrollArea = h("div", { class: "scroll-area", id: "view" });

    // ── bottom nav (mobile) ────────────────────────────────────────────
    this.bottomnav = h("nav", { class: "bottomnav", "aria-label": "Main navigation" });
    const inner = h("div", { class: "bottomnav-inner" });
    for (const item of MOBILE_NAV) {
      const btn = h("button", { class: "bnav-item", "data-route": item.id });
      btn.innerHTML = `${icon(item.icon, 21)}<span>${item.label}</span>`;
      btn.addEventListener("click", () => this.navigate(item.id));
      inner.append(btn);
    }
    this.bottomnav.append(inner);

    // ── player bar ─────────────────────────────────────────────────────
    this.playerbar = h("footer", { class: "playerbar", "aria-label": "Player" });
    this.buildPlayerbar();

    // ── mini player (mobile) ───────────────────────────────────────────
    this.miniplayer = h("div", { class: "miniplayer hidden" });
    this.buildMiniplayer();

    // ── full player ────────────────────────────────────────────────────
    this.fullplayer = h("section", { class: "fullplayer", "aria-label": "Now playing" });
    this.buildFullPlayer();

    // ── queue panel ────────────────────────────────────────────────────
    this.queuePanel = h("aside", { class: "queue-panel", "aria-label": "Play queue" });
    this.buildQueuePanel();

    this.unsubscribe = player.subscribe((snap) => this.onPlayer(snap));
  }

  private settingsButton(label: string, route: string): HTMLElement {
    const btn = h("button", { class: "nav-item", "data-route": route });
    btn.innerHTML = `${icon(route === "settings" ? "settings" : "info", 18)}<span>${label}</span>`;
    btn.addEventListener("click", () => this.navigate(route));
    return btn;
  }

  setRoute(route: string): void {
    this.currentRoute = route;
    this.sidebar.querySelectorAll<HTMLElement>(".nav-item").forEach((el) => {
      el.classList.toggle("active", el.dataset.route === route);
    });
    this.bottomnav.querySelectorAll<HTMLElement>(".bnav-item").forEach((el) => {
      el.classList.toggle("active", el.dataset.route === route);
    });
    if (route !== "search") this.searchInput.value = "";
  }

  mount(root: HTMLElement): void {
    root.innerHTML = "";
    const main = h("main", { class: "main" });
    main.append(this.topbar, this.scrollArea);
    root.append(this.sidebar, main, this.bottomnav, this.playerbar, this.miniplayer);
    document.body.append(this.fullplayer, this.queuePanel);
    return;
  }

  destroy(): void {
    this.unsubscribe?.();
  }

  // ══════════════════════════ playerbar ══════════════════════════════════
  private buildPlayerbar(): void {
    // left: now playing
    const np = h("div", { class: "nowplaying" });
    const cover = h("div", { class: "cover", title: "Open full player" });
    cover.addEventListener("click", () => this.openFullPlayer());
    const meta = h("div", { class: "meta" });
    np.append(cover, meta);

    // center: transport
    const transport = h("div", { class: "transport" });
    const btns = h("div", { class: "transport-btns" });

    const shuffle = h("button", { class: "tbtn", title: "Shuffle", "aria-label": "Shuffle" });
    shuffle.innerHTML = icon("shuffle", 18);
    shuffle.addEventListener("click", () => player.setShuffle(!player.snapshot().shuffle));

    const prev = h("button", { class: "tbtn", title: "Previous", "aria-label": "Previous track" });
    prev.innerHTML = icon("prev", 20);
    prev.addEventListener("click", () => void player.previous());

    const play = h("button", { class: "tbtn big", title: "Play", "aria-label": "Play or pause" });
    play.innerHTML = icon("play", 20);
    play.addEventListener("click", () => void player.toggle());

    const next = h("button", { class: "tbtn", title: "Next", "aria-label": "Next track" });
    next.innerHTML = icon("next", 20);
    next.addEventListener("click", () => void player.next());

    const repeat = h("button", { class: "tbtn", title: "Repeat", "aria-label": "Repeat mode" });
    repeat.innerHTML = icon("repeat", 18);
    repeat.addEventListener("click", () => player.cycleRepeat());

    btns.append(shuffle, prev, play, next, repeat);

    const progRow = h("div", { class: "progress-row" });
    const cur = h("span", { class: "time", text: "0:00" });
    const scrub = h("div", { class: "scrub", role: "slider", "aria-label": "Seek", tabindex: "0" });
    scrub.innerHTML = `<div class="scrub-track"><div class="scrub-buffer" style="width:0%"></div><div class="scrub-fill" style="width:0%"></div></div><div class="scrub-thumb" style="left:0%"></div>`;
    const total = h("span", { class: "time", text: "0:00" });
    this.wireScrub(scrub);
    progRow.append(cur, scrub, total);
    transport.append(btns, progRow);

    // right: volume + expand
    const right = h("div", { class: "player-right" });
    const muteBtn = h("button", { class: "tbtn", title: "Mute", "aria-label": "Mute" });
    muteBtn.innerHTML = icon("volumeHigh", 18);
    muteBtn.addEventListener("click", () => player.toggleMute());

    const volume = h("div", { class: "volume" });
    volume.innerHTML = `<div class="vol-track"><div class="vol-fill" style="width:90%"></div></div>`;
    const volTrack = volume.querySelector<HTMLElement>(".vol-track")!;
    const applyVol = (ev: PointerEvent) => {
      const rect = volTrack.getBoundingClientRect();
      player.setVolume(clamp((ev.clientX - rect.left) / rect.width, 0, 1));
    };
    volTrack.addEventListener("pointerdown", (ev) => {
      volTrack.setPointerCapture(ev.pointerId);
      applyVol(ev);
      const move = (e: PointerEvent) => applyVol(e);
      const up = () => {
        volTrack.removeEventListener("pointermove", move);
        volTrack.removeEventListener("pointerup", up);
      };
      volTrack.addEventListener("pointermove", move);
      volTrack.addEventListener("pointerup", up);
    });

    const expand = h("button", { class: "tbtn", title: "Full screen player", "aria-label": "Open full player" });
    expand.innerHTML = icon("expand", 18);
    expand.addEventListener("click", () => this.openFullPlayer());

    right.append(muteBtn, volume, expand);

    this.playerbar.append(np, transport, right);
    this.playerbarEls = { np, cover, meta, shuffle, prev, play, next, repeat, cur, scrub, total, muteBtn, volume: volTrack };
  }

  private playerbarEls!: {
    np: HTMLElement;
    cover: HTMLElement;
    meta: HTMLElement;
    shuffle: HTMLElement;
    prev: HTMLButtonElement;
    play: HTMLButtonElement;
    next: HTMLButtonElement;
    repeat: HTMLElement;
    cur: HTMLElement;
    scrub: HTMLElement;
    total: HTMLElement;
    muteBtn: HTMLButtonElement;
    volume: HTMLElement;
  };

  private wireScrub(scrub: HTMLElement): void {
    const pct = (ev: PointerEvent | MouseEvent) => {
      const rect = scrub.getBoundingClientRect();
      return clamp((ev.clientX - rect.left) / rect.width, 0, 1);
    };
    scrub.addEventListener("pointerdown", (ev) => {
      this.seekDragging = true;
      scrub.setPointerCapture(ev.pointerId);
      const snap = player.snapshot();
      const p = pct(ev);
      this.paintScrub(p, snap.durationMs);
      const move = (e: PointerEvent) => this.paintScrub(pct(e), snap.durationMs);
      const up = (e: PointerEvent) => {
        this.seekDragging = false;
        player.seek(pct(e) * snap.durationMs);
        scrub.removeEventListener("pointermove", move);
        scrub.removeEventListener("pointerup", up);
      };
      scrub.addEventListener("pointermove", move);
      scrub.addEventListener("pointerup", up);
    });
    scrub.addEventListener("keydown", (ev) => {
      const snap = player.snapshot();
      if (ev.key === "ArrowRight") player.seek(snap.currentMs + 5000);
      if (ev.key === "ArrowLeft") player.seek(snap.currentMs - 5000);
    });
  }

  private paintScrub(pctFraction: number, durationMs: number): void {
    const fill = this.playerbarEls?.scrub.querySelector<HTMLElement>(".scrub-fill");
    const thumb = this.playerbarEls?.scrub.querySelector<HTMLElement>(".scrub-thumb");
    if (fill) fill.style.width = `${pctFraction * 100}%`;
    if (thumb) thumb.style.left = `${pctFraction * 100}%`;
    if (this.playerbarEls) {
      this.playerbarEls.cur.textContent = formatTime(pctFraction * durationMs);
    }
  }

  // ══════════════════════════ mini player ════════════════════════════════
  private buildMiniplayer(): void {
    this.miniplayer.innerHTML = `
      <div class="cover"></div>
      <div class="meta"><div class="t"></div><div class="a"></div></div>
      <button class="tbtn" data-mini-toggle aria-label="Play or pause"></button>
      <button class="tbtn" data-mini-next aria-label="Next track"></button>
      <div class="mini-progress"><span style="width:0%"></span></div>`;
    const cover = this.miniplayer.querySelector<HTMLElement>(".cover")!;
    cover.addEventListener("click", () => this.openFullPlayer());
    this.miniplayer.querySelector<HTMLElement>(".meta")!.addEventListener("click", () => this.openFullPlayer());
    const toggle = this.miniplayer.querySelector<HTMLButtonElement>("[data-mini-toggle]")!;
    toggle.innerHTML = icon("play", 20);
    toggle.addEventListener("click", (ev) => {
      ev.stopPropagation();
      void player.toggle();
    });
    const next = this.miniplayer.querySelector<HTMLButtonElement>("[data-mini-next]")!;
    next.innerHTML = icon("next", 20);
    next.addEventListener("click", (ev) => {
      ev.stopPropagation();
      void player.next();
    });
  }

  // ══════════════════════════ full player ════════════════════════════════
  private buildFullPlayer(): void {
    this.fullplayer.innerHTML = `
      <div class="fp-bg"></div>
      <div class="fp-scrim"></div>
      <div class="fp-inner">
        <div class="fp-top">
          <button class="icon-btn" data-fp-close aria-label="Close full player">${icon("chevronDown", 22)}</button>
          <div class="label">Now playing</div>
          <button class="icon-btn" data-fp-queue aria-label="Queue">${icon("queue", 20)}</button>
        </div>
        <div class="fp-body">
          <div class="fp-art"></div>
          <div class="fp-info">
            <div class="kind"></div>
            <h1></h1>
            <div class="artist"></div>
            <div class="album"></div>
            <div class="fp-controls"></div>
            <div class="fp-extra"></div>
          </div>
        </div>
      </div>`;

    this.fullplayer.querySelector("[data-fp-close]")!.addEventListener("click", () => this.closeFullPlayer());
    this.fullplayer.querySelector("[data-fp-queue]")!.addEventListener("click", () => {
      this.queuePanel.classList.add("open");
    });

    const controls = this.fullplayer.querySelector<HTMLElement>(".fp-controls")!;
    const btns = h("div", { class: "transport-btns", style: "gap:18px" });
    const shuffle = h("button", { class: "tbtn", "aria-label": "Shuffle" });
    shuffle.innerHTML = icon("shuffle", 20);
    shuffle.addEventListener("click", () => player.setShuffle(!player.snapshot().shuffle));
    const prev = h("button", { class: "tbtn", "aria-label": "Previous" });
    prev.innerHTML = icon("prev", 26);
    prev.addEventListener("click", () => void player.previous());
    const play = h("button", { class: "tbtn big", "aria-label": "Play or pause", style: "width:64px;height:64px" });
    play.innerHTML = icon("play", 28);
    play.addEventListener("click", () => void player.toggle());
    const next = h("button", { class: "tbtn", "aria-label": "Next" });
    next.innerHTML = icon("next", 26);
    next.addEventListener("click", () => void player.next());
    const repeat = h("button", { class: "tbtn", "aria-label": "Repeat" });
    repeat.innerHTML = icon("repeat", 20);
    repeat.addEventListener("click", () => player.cycleRepeat());
    btns.append(shuffle, prev, play, next, repeat);

    const progRow = h("div", { class: "progress-row", style: "max-width:none;margin-top:22px" });
    const cur = h("span", { class: "time", text: "0:00" });
    const scrub = h("div", { class: "scrub", role: "slider", "aria-label": "Seek" });
    scrub.innerHTML = `<div class="scrub-track"><div class="scrub-buffer" style="width:0%"></div><div class="scrub-fill" style="width:0%"></div></div><div class="scrub-thumb" style="left:0%"></div>`;
    const total = h("span", { class: "time", text: "0:00" });
    this.wireScrub(scrub);
    progRow.append(cur, scrub, total);
    controls.append(btns, progRow);

    const extra = this.fullplayer.querySelector<HTMLElement>(".fp-extra")!;
    const likeBtn = h("button", { class: "icon-btn", title: "Like", style: "width:42px;height:42px" });
    likeBtn.innerHTML = icon("heart", 20);
    likeBtn.addEventListener("click", () => {
      const t = player.snapshot().track;
      if (!t) return;
      const on = !likeBtn.classList.contains("on");
      likeBtn.classList.toggle("on", on);
      void api.setLike(t, on).then(() => toast(on ? "Added to Liked Songs" : "Removed", "success")).catch((e: Error) => toast(e.message, "error"));
    });
    const lyricsBtn = h("button", { class: "icon-btn", title: "Lyrics", style: "width:42px;height:42px" });
    lyricsBtn.innerHTML = icon("lyrics", 20);
    lyricsBtn.addEventListener("click", () => {
      this.closeFullPlayer();
      this.navigate("lyrics");
    });
    const addBtn = h("button", { class: "icon-btn", title: "Add to playlist", style: "width:42px;height:42px" });
    addBtn.innerHTML = icon("plus", 20);
    addBtn.addEventListener("click", () => {
      const t = player.snapshot().track;
      if (t) openTrackAddDialog(t);
    });
    extra.append(likeBtn, lyricsBtn, addBtn);

    this.fullEls = {
      bg: this.fullplayer.querySelector(".fp-bg")!,
      art: this.fullplayer.querySelector(".fp-art")!,
      kind: this.fullplayer.querySelector(".kind")!,
      title: this.fullplayer.querySelector("h1")!,
      artist: this.fullplayer.querySelector(".artist")!,
      album: this.fullplayer.querySelector(".album")!,
      play,
      shuffle,
      repeat,
      cur,
      scrub,
      total,
      likeBtn,
    };
  }

  private fullEls!: {
    bg: HTMLElement;
    art: HTMLElement;
    kind: HTMLElement;
    title: HTMLElement;
    artist: HTMLElement;
    album: HTMLElement;
    play: HTMLElement;
    shuffle: HTMLElement;
    repeat: HTMLElement;
    cur: HTMLElement;
    scrub: HTMLElement;
    total: HTMLElement;
    likeBtn: HTMLElement;
  };

  openFullPlayer(): void {
    this.fullplayer.classList.add("open");
  }

  closeFullPlayer(): void {
    this.fullplayer.classList.remove("open");
  }

  // ══════════════════════════ queue panel ════════════════════════════════
  private buildQueuePanel(): void {
    this.queuePanel.innerHTML = `
      <div class="panel-head">
        <h2>Queue</h2>
        <div class="row" style="gap:6px">
          <button class="btn" data-queue-clear style="padding:7px 12px;font-size:12px">Clear</button>
          <button class="icon-btn" data-queue-close aria-label="Close queue">${icon("close", 18)}</button>
        </div>
      </div>
      <div class="panel-body"></div>`;
    this.queuePanel.querySelector("[data-queue-close]")!.addEventListener("click", () => {
      this.queuePanel.classList.remove("open");
    });
    this.queuePanel.querySelector("[data-queue-clear]")!.addEventListener("click", () => {
      player.clearQueue();
      toast("Queue cleared");
    });
  }

  private renderQueue(snap: PlayerSnapshot): void {
    // Rebuild only when the queue actually changes, so the panel does not jump
    // on every timeupdate tick.
    const signature = `${snap.queue.map((t) => t.id).join("|")}#${snap.index}`;
    const body = this.queuePanel.querySelector<HTMLElement>(".panel-body")!;
    if (signature === this.queueSignature) return;
    this.queueSignature = signature;
    body.replaceChildren();
    if (snap.queue.length === 0) {
      const div = h("div", { class: "state" });
      div.innerHTML = `${icon("queue", 34)}<p>Nothing queued yet. Play something to start.</p>`;
      body.append(div);
      return;
    }
    if (snap.index > 0) body.append(h("div", { class: "nav-label", text: "Playing" }));
    snap.queue.forEach((track, i) => {
      if (i === snap.index) body.append(h("div", { class: "nav-label", text: "Now playing" }));
      if (i === snap.index + 1) body.append(h("div", { class: "nav-label", text: "Next up" }));
      const remove = h("button", { class: "icon-btn", "aria-label": "Remove from queue" });
      remove.innerHTML = icon("close", 15);
      remove.addEventListener("click", (ev) => {
        ev.stopPropagation();
        player.removeFromQueue(i);
      });
      const row = compactTrackRow(track, i === snap.index, () => {
        void player.setQueue(snap.queue, i);
      }, remove);
      body.append(row);
    });
  }

  private queueSignature = "";

  // ══════════════════════════ state → UI ═════════════════════════════════
  private onPlayer(snap: PlayerSnapshot): void {
    const p = this.playerbarEls;
    const track = snap.track;
    const hasTrack = Boolean(track);

    // playerbar now-playing
    p.cover.replaceChildren(
      track
        ? artBox(track, "")
        : Object.assign(document.createElement("div"), { className: "art-fallback", textContent: "♪" }),
    );
    if (track) {
      p.cover.style.background = artworkFallback(track);
      p.meta.innerHTML = `<div class="t">${escapeHtml(track.title)}</div><div class="a">${escapeHtml(
        track.artist || "Unknown artist",
      )}</div>`;
    } else {
      p.cover.style.background = "linear-gradient(135deg,#2a2340,#1a1526)";
      p.meta.innerHTML = `<div class="np-empty">Nothing playing</div>`;
    }

    // transport buttons
    p.play.innerHTML = snap.loading ? `<div class="spinner"></div>` : icon(snap.playing ? "pause" : "play", 20);
    p.play.disabled = !hasTrack;
    p.prev.disabled = !hasTrack;
    p.next.disabled = !hasTrack;
    (p.shuffle as HTMLButtonElement).classList.toggle("on", snap.shuffle);
    (p.repeat as HTMLButtonElement).classList.toggle("on", snap.repeat !== "off");
    p.repeat.innerHTML = icon(snap.repeat === "one" ? "repeatOne" : "repeat", 18);
    p.repeat.title = snap.repeat === "off" ? "Repeat off" : snap.repeat === "all" ? "Repeat all" : "Repeat one";

    const dur = snap.durationMs || track?.durationMs || 0;
    const displayCur = this.seekDragging ? snap.currentMs : snap.currentMs;
    if (!this.seekDragging) {
      const frac = dur > 0 ? clamp(snap.currentMs / dur, 0, 1) : 0;
      const fill = p.scrub.querySelector<HTMLElement>(".scrub-fill");
      const thumb = p.scrub.querySelector<HTMLElement>(".scrub-thumb");
      const buffer = p.scrub.querySelector<HTMLElement>(".scrub-buffer");
      if (fill) fill.style.width = `${frac * 100}%`;
      if (thumb) thumb.style.left = `${frac * 100}%`;
      if (buffer) buffer.style.width = `${clamp(snap.buffered, 0, 100)}%`;
    }
    p.cur.textContent = formatTime(displayCur);
    p.total.textContent = formatTime(dur);

    p.muteBtn.innerHTML = icon(snap.muted || snap.volume === 0 ? "volumeMute" : "volumeHigh", 18);
    const volFill = p.volume.querySelector<HTMLElement>(".vol-fill");
    if (volFill) volFill.style.width = `${(snap.muted ? 0 : snap.volume) * 100}%`;

    // mini player
    const mini = this.miniplayer;
    mini.classList.toggle("hidden", !track);
    if (track) {
      const cover = mini.querySelector<HTMLElement>(".cover")!;
      cover.replaceChildren(artBox(track, ""));
      mini.querySelector<HTMLElement>(".t")!.textContent = track.title;
      mini.querySelector<HTMLElement>(".a")!.textContent = track.artist;
      const toggle = mini.querySelector<HTMLButtonElement>("[data-mini-toggle]")!;
      toggle.innerHTML = icon(snap.playing ? "pause" : "play", 20);
      const prog = mini.querySelector<HTMLElement>(".mini-progress span")!;
      prog.style.width = `${dur > 0 ? clamp((snap.currentMs / dur) * 100, 0, 100) : 0}%`;
    }

    // full player
    if (this.fullplayer.classList.contains("open") || this.lastFullTrackId !== track?.id) {
      this.syncFullPlayer(snap);
    }

    if (this.queuePanel.classList.contains("open")) this.renderQueue(snap);

    // surface stream errors once per change
    if (snap.error && snap.error !== this.lastError) {
      this.lastError = snap.error;
      toast(snap.error, "error");
    }
    if (!snap.error) this.lastError = null;
  }

  private lastError: string | null = null;

  private syncFullPlayer(snap: PlayerSnapshot): void {
    const e = this.fullEls;
    const track: Track | null = snap.track;
    this.lastFullTrackId = track?.id ?? null;
    if (!track) {
      e.title.textContent = "Nothing playing";
      e.artist.textContent = "";
      e.album.textContent = "";
      return;
    }
    e.art.replaceChildren(artBox(track, ""));
    e.bg.style.backgroundImage = track.artwork && !track.artwork.startsWith("localart:") ? `url("${track.artwork}")` : "none";
    e.bg.style.background = track.artwork && !track.artwork.startsWith("localart:") ? "" : artworkFallback(track);
    e.kind.textContent = snap.kind === "preview" ? "30-second preview" : snap.kind === "full" ? "Full song" : "";
    e.title.textContent = track.title;
    e.artist.textContent = track.artist;
    e.album.textContent = track.album ? `${track.album}${track.year ? ` · ${track.year}` : ""}` : "";
    e.play.innerHTML = snap.loading ? `<div class="spinner"></div>` : icon(snap.playing ? "pause" : "play", 28);
    e.shuffle.classList.toggle("on", snap.shuffle);
    e.repeat.classList.toggle("on", snap.repeat !== "off");
    e.repeat.innerHTML = icon(snap.repeat === "one" ? "repeatOne" : "repeat", 20);
    const dur = snap.durationMs || track.durationMs || 0;
    const frac = dur > 0 ? clamp(snap.currentMs / dur, 0, 1) : 0;
    const f = e.scrub.querySelector<HTMLElement>(".scrub-fill");
    const t = e.scrub.querySelector<HTMLElement>(".scrub-thumb");
    if (f) f.style.width = `${frac * 100}%`;
    if (t) t.style.left = `${frac * 100}%`;
    e.cur.textContent = formatTime(snap.currentMs);
    e.total.textContent = formatTime(dur);
  }
}

/** Keyboard + media-key shortcuts shared by the whole app. */
export function initialiseGlobalShortcuts(): void {
  document.addEventListener("keydown", (ev) => {
    const target = ev.target as HTMLElement;
    if (target.matches("input, textarea") || target.isContentEditable) return;
    switch (ev.key) {
      case " ":
        ev.preventDefault();
        void player.toggle();
        break;
      case "ArrowRight":
        if (ev.shiftKey) player.seek(player.snapshot().currentMs + 10000);
        break;
      case "ArrowLeft":
        if (ev.shiftKey) player.seek(player.snapshot().currentMs - 10000);
        break;
      case "MediaPlayPause":
        void player.toggle();
        break;
      case "MediaTrackNext":
        void player.next();
        break;
      case "MediaTrackPrevious":
        void player.previous();
        break;
    }
  });
}

/** Application shell: navigation, the persistent player, full-screen player,
 * queue drawer, mobile mini-player and toasts. */
import { player, type PlayerSnapshot } from "../core/player";
import { escapeHtml, h, clamp } from "../lib/dom";
import { artworkFallback, formatTime, isLiveStream } from "../lib/format";
import { icon } from "../lib/icons";
import logoUrl from "../assets/logo-256.png";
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
      { id: "genre", label: "Genres", icon: "filter" },
      { id: "charts", label: "Charts", icon: "flame" },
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
      { id: "folders", label: "Folders", icon: "window" },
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
  private lastLive = false;
  private lastPlayingState = false;

  constructor(private navigate: (route: string, param?: string) => void) {
    // ── sidebar ────────────────────────────────────────────────────────
    this.sidebar = h("aside", { class: "sidebar", "aria-label": "Primary navigation" });
    const brand = h("div", { class: "brand" });
    // The client's artwork, shipped as a bundled asset so it works offline and
    // on both platforms. `loading="eager"` because it is the very first thing
    // painted in the sidebar and a lazy image would pop in after the nav.
    brand.innerHTML = `<img class="brand-logo" src="${logoUrl}" alt="" aria-hidden="true" />
      <div class="brand-text"><strong>Just</strong><span>Music</span></div>`;
    this.sidebar.append(brand);

    // The nav list scrolls on its own; Settings/About stay pinned at the bottom
    // so they are reachable at any window height.
    const navScroll = h("div", { class: "nav-scroll" });
    for (const group of DESKTOP_NAV) {
      navScroll.append(h("div", { class: "nav-label", text: group.section }));
      for (const item of group.items) {
        const btn = h("button", { class: "nav-item", "data-route": item.id });
        btn.innerHTML = `${icon(item.icon, 18)}<span>${item.label}</span>`;
        btn.addEventListener("click", () => this.navigate(item.id));
        navScroll.append(btn);
      }
    }
    this.sidebar.append(navScroll);

    const foot = h("div", { class: "sidebar-foot" });
    foot.append(
      this.settingsButton("Profile", "user"),
      this.settingsButton("Settings", "settings"),
      this.settingsButton("About", "info"),
    );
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
    const changed = this.currentRoute !== route;
    this.currentRoute = route;
    this.sidebar.querySelectorAll<HTMLElement>(".nav-item").forEach((el) => {
      el.classList.toggle("active", el.dataset.route === route);
    });
    this.bottomnav.querySelectorAll<HTMLElement>(".bnav-item").forEach((el) => {
      el.classList.toggle("active", el.dataset.route === route);
    });
    if (route !== "search") this.searchInput.value = "";
    // New screen starts at the top; stale scroll positions on a fresh page are
    // disorienting and also leave the glass header in the wrong state.
    if (changed) {
      this.scrollArea.scrollTop = 0;
      this.topbar.classList.remove("scrolled");
    }
  }

  mount(root: HTMLElement): void {
    root.innerHTML = "";
    const main = h("main", { class: "main" });
    this.scrollArea.addEventListener(
      "scroll",
      () => {
        this.topbar.classList.toggle("scrolled", this.scrollArea.scrollTop > 8);
      },
      { passive: true },
    );
    main.append(this.topbar, this.scrollArea);
    root.append(this.sidebar, main, this.bottomnav, this.playerbar, this.miniplayer);
    document.body.append(this.fullplayer, this.queuePanel);
    // Lyric line offsets only change when the pane's width/height changes, so
    // one listener invalidates the cache instead of measuring on every tick.
    let resizeRaf = 0;
    window.addEventListener(
      "resize",
      () => {
        cancelAnimationFrame(resizeRaf);
        resizeRaf = requestAnimationFrame(() => {
          this.lyricGeom = null;
        });
      },
      { passive: true },
    );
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
    const cur = h("span", { class: "time time-cur", text: "0:00" });
    const scrub = h("div", { class: "scrub", role: "slider", "aria-label": "Seek", tabindex: "0" });
    scrub.innerHTML = `<div class="scrub-track"><div class="scrub-buffer" style="width:0%"></div><div class="scrub-fill" style="width:0%"></div></div><div class="scrub-thumb" style="left:0%"></div>`;
    const total = h("span", { class: "time time-total", text: "0:00" });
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
      // `.dragging` enlarges the thumb, which is the only feedback that says
      // "the drag was picked up" — without it a tap-and-hold looks ignored.
      scrub.classList.add("dragging");
      scrub.setPointerCapture(ev.pointerId);
      const snap = player.snapshot();
      const p = pct(ev);
      this.paintScrub(p, snap.durationMs);
      const move = (e: PointerEvent) => this.paintScrub(pct(e), snap.durationMs);
      const up = (e: PointerEvent) => {
        this.seekDragging = false;
        scrub.classList.remove("dragging");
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
          <button class="icon-btn" data-fp-lyrics-toggle aria-label="Toggle lyrics">${icon("lyrics", 20)}</button>
        </div>

        <div class="fp-workspace">
          <!-- Pane 1: artwork + transport + metadata -->
          <section class="fp-pane fp-now">
            <div class="fp-art"></div>
            <div class="fp-info">
              <div class="kind"></div>
              <h1></h1>
              <div class="artist"></div>
              <div class="album"></div>
              <div class="fp-controls"></div>
              <div class="fp-extra"></div>
            </div>
          </section>

          <!-- Pane 2: lyrics as a live sidecar (the signature of the reference) -->
          <section class="fp-pane fp-lyrics" aria-label="Lyrics">
            <header class="pane-head">
              <h2>Lyrics</h2>
              <span class="pane-note" data-lyrics-note></span>
            </header>
            <div class="lyrics-body" data-lyrics-body>
              <div class="lyrics-hint">Play a track to load its lyrics.</div>
            </div>
          </section>

          <!-- Pane 3: queue -->
          <aside class="fp-pane fp-queue" aria-label="Up next">
            <header class="pane-head">
              <h2>Up next</h2>
              <button class="icon-btn" data-fp-queue-clear aria-label="Clear queue">${icon("trash", 15)}</button>
            </header>
            <div class="fp-queue-body" data-fp-queue-body></div>
          </aside>
        </div>
      </div>`;

    this.fullplayer.querySelector("[data-fp-close]")!.addEventListener("click", () => this.closeFullPlayer());
    // Lyrics sidecar toggle: on wide screens it collapses the pane and lets the
    // artwork pane breathe; on narrow screens it switches between panes.
    const lyricsToggle = this.fullplayer.querySelector("[data-fp-lyrics-toggle]")!;
    lyricsToggle.addEventListener("click", () => {
      this.fullplayer.classList.toggle("lyrics-hidden");
    });
    this.fullplayer.querySelector("[data-fp-queue-clear]")!.addEventListener("click", () => {
      player.clearQueue();
      toast("Queue cleared");
    });
    this.fullLyricsBody = this.fullplayer.querySelector<HTMLElement>("[data-lyrics-body]")!;
    this.fullLyricsNote = this.fullplayer.querySelector<HTMLElement>("[data-lyrics-note]")!;
    this.fullQueueBody = this.fullplayer.querySelector<HTMLElement>("[data-fp-queue-body]")!;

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
    const cur = h("span", { class: "time time-cur", text: "0:00" });
    const scrub = h("div", { class: "scrub", role: "slider", "aria-label": "Seek" });
    scrub.innerHTML = `<div class="scrub-track"><div class="scrub-buffer" style="width:0%"></div><div class="scrub-fill" style="width:0%"></div></div><div class="scrub-thumb" style="left:0%"></div>`;
    const total = h("span", { class: "time time-total", text: "0:00" });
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
    snap.queue.forEach((track, i) => {
      // One section label per group: "Now playing", then "Next up" once.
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
  /**
   * The player emits on every `timeupdate` (~4x/s). Everything expensive is
   * therefore gated on a *signature* of what actually changed: artwork and text
   * are only rebuilt when the track changes, and the progress paint is a couple
   * of style writes. Rebuilding innerHTML/DOM here was the main source of jank.
   */
  private lastTrackSignature = "";

  private onPlayer(snap: PlayerSnapshot): void {
    const p = this.playerbarEls;
    const track = snap.track;
    const hasTrack = Boolean(track);

    // ── track-level changes (rare) ──────────────────────────────────────
    const signature = track ? `${track.id}|${track.artwork ?? ""}` : "none";
    if (signature !== this.lastTrackSignature) {
      this.lastTrackSignature = signature;
      if (track) {
        p.cover.replaceChildren(artBox(track, ""));
        p.meta.replaceChildren(
          h("div", { class: "t", text: track.title }),
          h("div", { class: "a", text: track.artist || "Unknown artist" }),
        );
        p.cover.title = `${track.title} — ${track.artist}`;
      } else {
        p.cover.classList.add("idle");
        p.cover.replaceChildren(Object.assign(document.createElement("span"), { innerHTML: icon("music", 19) }));
        p.meta.replaceChildren(
          Object.assign(h("div", { class: "np-empty" }), {
            innerHTML:
              '<div class="t">Nothing playing</div><div class="a">Pick a song to start listening</div>',
          }),
        );
      }
      if (track) p.cover.classList.remove("idle");
      // A 200 ms fade on the metadata only, so the title change reads as a
      // deliberate swap rather than a text flicker. Class re-added each time so
      // the animation replays; it is the one animated element in the bar.
      if (track && this.lastTrackSignature !== "none") {
        p.meta.classList.remove("meta-changed");
        void p.meta.offsetWidth;
        p.meta.classList.add("meta-changed");
      }
      // Only rebuild the whole full-player on a track change — it is dominated
      // by `artBox` + `artworkFallback` and has no business running per tick.
      this.syncFullPlayer(snap);
      this.syncMiniPlayer(snap);
    }

    // `is-playing` drives the cover float and the paused-photograph look.
    if (snap.playing !== this.lastPlayingState) {
      this.lastPlayingState = snap.playing;
      this.playerbar.classList.toggle("is-playing", snap.playing);
    }

    // ── transport state (cheap, only when it changes) ───────────────────
    // One place decides what the transport button shows: spinner while a stream
    // is being resolved, otherwise play/pause. Keyed on both inputs so a load
    // that ends with no play-state change still restores the icon.
    const transportKey = `${snap.loading ? "L" : "-"}${snap.playing ? "P" : "-"}`;
    if (transportKey !== this.lastTransportKey) {
      this.lastTransportKey = transportKey;
      const spinner = `<div class="spinner"></div>`;
      const glyph = snap.playing ? "pause" : "play";
      p.play.innerHTML = snap.loading ? spinner : icon(glyph, 17);
      this.fullEls.play.innerHTML = snap.loading ? spinner : icon(glyph, 26);
      this.syncMiniToggle(snap);
    }
    p.play.disabled = !hasTrack;
    p.prev.disabled = !hasTrack;
    p.next.disabled = !hasTrack;

    if (snap.shuffle !== this.lastShuffle) {
      this.lastShuffle = snap.shuffle;
      p.shuffle.classList.toggle("on", snap.shuffle);
      this.fullEls.shuffle.classList.toggle("on", snap.shuffle);
    }
    if (snap.repeat !== this.lastRepeat) {
      this.lastRepeat = snap.repeat;
      const on = snap.repeat !== "off";
      p.repeat.classList.toggle("on", on);
      this.fullEls.repeat.classList.toggle("on", on);
      p.repeat.innerHTML = icon(snap.repeat === "one" ? "repeatOne" : "repeat", 16);
      this.fullEls.repeat.innerHTML = icon(snap.repeat === "one" ? "repeatOne" : "repeat", 18);
      p.repeat.title = snap.repeat === "off" ? "Repeat off" : snap.repeat === "all" ? "Repeat all" : "Repeat one";
    }

    // ── progress: style writes only ─────────────────────────────────────
    // Lyric highlight is part of progress: one class toggle per second-ish
    // change, and a no-op when the containing line has not changed.
    if (this.fullplayer.classList.contains("open")) this.tickLyrics(snap.currentMs);
    // Live streams (internet radio) have no duration and cannot be seeked, so
    // the bar would be a permanently-empty lie. Show a LIVE marker instead.
    const live = track ? isLiveStream(track.provider) : false;
    if (live !== this.lastLive) {
      this.lastLive = live;
      this.playerbar.classList.toggle("is-live", live);
      this.fullplayer.classList.toggle("is-live", live);
      this.fullEls.total.textContent = live ? "LIVE" : this.fullEls.total.textContent;
      p.total.textContent = live ? "LIVE" : p.total.textContent;
    }
    const dur = snap.durationMs || track?.durationMs || 0;
    if (!this.seekDragging && !live) {
      const frac = dur > 0 ? clamp(snap.currentMs / dur, 0, 1) : 0;
      const scrubs = [p.scrub, this.fullEls.scrub];
      for (const el of scrubs) {
        const fill = el.querySelector<HTMLElement>(".scrub-fill");
        const thumb = el.querySelector<HTMLElement>(".scrub-thumb");
        if (fill) fill.style.width = `${frac * 100}%`;
        if (thumb) thumb.style.left = `${frac * 100}%`;
      }
      const buffer = p.scrub.querySelector<HTMLElement>(".scrub-buffer");
      if (buffer) buffer.style.width = `${clamp(snap.buffered, 0, 100)}%`;
      if (track) this.updatePositionState(snap);
    }
    // A live stream has no timeline: its clock reads the connection state, not a
    // position. Computed after the live block above so it is not overwritten.
    const curText = live ? (snap.playing ? "LIVE" : "Paused") : formatTime(snap.currentMs);
    if (curText !== this.lastCurText) {
      this.lastCurText = curText;
      p.cur.textContent = curText;
      this.fullEls.cur.textContent = curText;
      const prog = this.miniplayer.querySelector<HTMLElement>(".mini-progress span");
      if (prog) prog.style.width = `${dur > 0 ? clamp((snap.currentMs / dur) * 100, 0, 100) : 0}%`;
    }
    const totalText = live ? "LIVE" : formatTime(dur);
    if (totalText !== this.lastTotalText) {
      this.lastTotalText = totalText;
      p.total.textContent = totalText;
      this.fullEls.total.textContent = totalText;
    }

    // ── volume ──────────────────────────────────────────────────────────
    const volLevel = snap.muted ? 0 : snap.volume;
    if (volLevel !== this.lastVolume) {
      this.lastVolume = volLevel;
      p.muteBtn.innerHTML = icon(volLevel === 0 ? "volumeMute" : "volumeHigh", 17);
      const volFill = p.volume.querySelector<HTMLElement>(".vol-fill");
      if (volFill) volFill.style.width = `${volLevel * 100}%`;
    }

    // ── queue panel (only while open) ───────────────────────────────────
    if (this.queuePanel.classList.contains("open")) this.renderQueue(snap);

    // ── errors: one toast per distinct message ──────────────────────────
    if (snap.error && snap.error !== this.lastError) {
      this.lastError = snap.error;
      toast(snap.error, "error");
    }
    if (!snap.error) this.lastError = null;
  }

  private lastTransportKey = "";
  private lastShuffle = false;
  private lastRepeat: string = "off";
  private lastVolume = 1;
  private lastCurText = "";
  private lastTotalText = "";
  private lastPositionUpdate = 0;

  /** Throttled Media Session position report (the API rejects chatty updates). */
  private updatePositionState(snap: PlayerSnapshot): void {
    if (typeof navigator === "undefined" || !("mediaSession" in navigator)) return;
    const now = performance.now();
    if (now - this.lastPositionUpdate < 1500) return;
    this.lastPositionUpdate = now;
    if (typeof navigator.mediaSession.setPositionState !== "function") return;
    const dur = snap.durationMs / 1000;
    if (!Number.isFinite(dur) || dur <= 0) return;
    try {
      navigator.mediaSession.setPositionState({
        duration: dur,
        position: Math.min(snap.currentMs / 1000, dur),
        playbackRate: 1,
      });
    } catch {
      /* runtime-specific rejection; not important */
    }
  }

  private syncMiniPlayer(snap: PlayerSnapshot): void {
    const track = snap.track;
    const mini = this.miniplayer;
    mini.classList.toggle("hidden", !track);
    if (!track) return;
    const cover = mini.querySelector<HTMLElement>(".cover")!;
    cover.replaceChildren(artBox(track, ""));
    mini.querySelector<HTMLElement>(".t")!.textContent = track.title;
    mini.querySelector<HTMLElement>(".a")!.textContent = track.artist;
    this.syncMiniToggle(snap);
  }

  private syncMiniToggle(snap: PlayerSnapshot): void {
    const toggle = this.miniplayer.querySelector<HTMLButtonElement>("[data-mini-toggle]");
    if (toggle) toggle.innerHTML = icon(snap.playing ? "pause" : "play", 19);
  }

  private lastError: string | null = null;

  // ── full-player panes ────────────────────────────────────────────────
  private fullLyricsBody!: HTMLElement;
  private fullLyricsNote!: HTMLElement;
  private fullQueueBody!: HTMLElement;
  private lyricsFor: string | null = null;
  /** Kept for the lyric pane's loading/empty/error styling hooks. */
  private lyricsState: "idle" | "loading" | "ok" | "none" | "error" = "idle";
  /** Synced lyric lines currently mounted, in time order. */
  private lyricLines: Array<{ at: number; el: HTMLElement }> = [];
  /**
   * Cached `offsetTop` of each line, measured in ONE batch after mount.
   *
   * Measuring per highlight would read layout right after writing a class and
   * force a synchronous re-layout of the whole 3-pane workspace on every lyric
   * change — measured at ~600 ms worst-frame with the player open. The geometry
   * is invalidated on resize instead, which is the only time it can change.
   */
  private lyricGeom: number[] | null = null;
  /** Index of the highlighted line; -1 when nothing has been highlighted yet. */
  private lyricActive = -1;
  private fullQueueSig = "";

  /**
   * Track-level full-player rebuild. Deliberately NOT called per tick: it
   * builds artwork (an `artBox` element plus a seeded gradient) and the player
   * already has a cheap per-tick path for progress and the transport icon.
   */
  private syncFullPlayer(snap: PlayerSnapshot): void {
    const e = this.fullEls;
    const track: Track | null = snap.track;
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

    // Panes are populated once per track (guarded by id), never per tick.
    this.loadLyricsFor(track);
    this.renderFullQueue(snap);
  }

  /** Loads lyrics into the sidecar pane once per track. */
  private loadLyricsFor(track: Track): void {
    if (this.lyricsFor === track.id && (this.lyricsState === "ok" || this.lyricsState === "none")) return;
    this.lyricsFor = track.id;
    this.lyricsState = "loading";
    this.fullLyricsNote.textContent = "";
    this.fullLyricsBody.dataset.state = "loading";
    this.lyricLines = [];
    this.lyricActive = -1;
    this.fullLyricsBody.replaceChildren(h("div", { class: "lyrics-skeleton" }));

    api
      .lyrics(track)
      .then((res) => {
        if (this.lyricsFor !== track.id) return; // track changed meanwhile
        const synced = res.synced ?? [];
        const text = (res.text ?? "").trim();
        this.fullLyricsNote.textContent = res.note ?? (res.source ? res.source : "");

        if (synced.length > 0) {
          this.lyricsState = "ok";
          this.fullLyricsBody.dataset.state = "ok";
          this.renderSyncedLyrics(synced, res.sourceUrl ?? null);
          return;
        }
        if (text) {
          this.lyricsState = "ok";
          this.fullLyricsBody.dataset.state = "ok";
          this.fullLyricsBody.replaceChildren(h("div", { class: "lyrics-text", text }));
          return;
        }
        this.lyricsState = "none";
        this.fullLyricsBody.dataset.state = "none";
        const empty = h("div", { class: "lyrics-hint" });
        empty.innerHTML = `${icon("lyrics", 22)}<p>No lyrics for this track yet.</p>
          <p class="sub">LRCLIB is community-maintained, so newer and regional releases are
          sometimes missing. Instrumental tracks have none by definition.</p>`;
        this.fullLyricsBody.replaceChildren(empty);
      })
      .catch(() => {
        if (this.lyricsFor !== track.id) return;
        this.lyricsState = "error";
        this.fullLyricsBody.dataset.state = "error";
        this.lyricLines = [];
        const el = h("div", { class: "lyrics-hint" });
        el.innerHTML = `${icon("wifiOff", 22)}<p>Could not load lyrics.</p>
          <p class="sub">The lyrics service did not answer. Playback is unaffected.</p>`;
        this.fullLyricsBody.replaceChildren(el);
      });
  }

  /**
   * Mounts time-synced lines. Each line is one node and the active line is
   * toggled with a class — no re-render per tick, no layout thrash.
   */
  private renderSyncedLyrics(
    lines: Array<{ timeMs: number; text: string }>,
    sourceUrl: string | null,
  ): void {
    const wrap = h("div", { class: "lyrics-synced" });
    this.lyricLines = [];
    this.lyricActive = -1;
    for (const line of lines) {
      const el = h("p", { class: "lyric-line", text: line.text || "\u00a0" });
      el.dataset.at = String(line.timeMs);
      wrap.append(el);
      this.lyricLines.push({ at: line.timeMs, el });
    }
    if (sourceUrl) {
      const credit = h("a", {
        class: "lyrics-credit",
        text: "Lyrics from LRCLIB",
        href: sourceUrl,
      });
      credit.addEventListener("click", (ev) => {
        ev.preventDefault();
        void import("@tauri-apps/plugin-opener")
          .then((m) => m.openUrl(sourceUrl))
          .catch(() => toast("Could not open the browser"));
      });
      wrap.append(credit);
    }
    this.fullLyricsBody.replaceChildren(wrap);
    this.lyricGeom = null;
    // Apply the current position immediately so the pane is not stale for a beat.
    this.tickLyrics(player.snapshot().currentMs);
  }

  /** Highlights the line whose window contains the playhead. Pure class toggling. */
  private tickLyrics(ms: number): void {
    const lines = this.lyricLines;
    if (lines.length === 0) return;
    let idx = -1;
    // Lines are sorted; a linear walk of ~60 entries per tick is cheaper than
    // any DOM measurement, but avoid it entirely when the index cannot change.
    if (this.lyricActive >= 0 && this.lyricActive < lines.length) {
      const cur = lines[this.lyricActive];
      const next = lines[this.lyricActive + 1];
      if (ms >= cur.at && (!next || ms < next.at)) return;
    }
    for (let i = 0; i < lines.length; i += 1) {
      if (lines[i].at <= ms + 120) idx = i;
      else break;
    }
    if (idx === this.lyricActive) return;
    const prev = this.lyricActive >= 0 ? lines[this.lyricActive] : null;
    if (prev) prev.el.classList.remove("active");
    this.lyricActive = idx;
    if (idx < 0) return;
    lines[idx].el.classList.add("active");
    // Keep the active line in view. Geometry was measured once at mount, so
    // this is a pure write — no layout read, no forced reflow.
    if (!this.fullplayer.classList.contains("open")) return;
    const body = this.fullLyricsBody;
    if (this.lyricGeom === null) {
      // One batched read for every line, then never again until the pane
      // resizes. Cheap: a single layout pass at mount time.
      this.lyricGeom = lines.map((l) => l.el.offsetTop);
    }
    const top = this.lyricGeom[idx] ?? 0;
    const target = top - body.clientHeight / 2 + 28;
    body.scrollTo({ top: Math.max(0, target), behavior: "smooth" });
  }

  /** Renders the "Up next" pane; rebuilds only when the queue actually changes. */
  private renderFullQueue(snap: PlayerSnapshot): void {
    const upcoming = snap.queue.slice(snap.index + 1);
    const sig = upcoming.map((t) => t.id).join("|");
    if (sig === this.fullQueueSig) return;
    this.fullQueueSig = sig;

    this.fullQueueBody.replaceChildren();
    if (upcoming.length === 0) {
      const el = h("div", { class: "queue-empty" });
      el.innerHTML = `${icon("queue", 20)}<p>Nothing queued after this.</p>`;
      this.fullQueueBody.append(el);
      return;
    }
    upcoming.slice(0, 40).forEach((track, i) => {
      const row = h("button", { class: "fp-q-row" });
      row.append(artBox(track, "fp-q-art"));
      const text = h("div", { class: "fp-q-text" });
      text.innerHTML = `<div class="t">${escapeHtml(track.title)}</div>
        <div class="a">${escapeHtml(track.artist || "Unknown")}</div>`;
      row.append(text);
      if (track.audio === "preview") {
        row.append(h("span", { class: "tag preview", text: "30s" }));
      }
      row.addEventListener("click", () => void player.setQueue(snap.queue, snap.index + 1 + i));
      this.fullQueueBody.append(row);
    });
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

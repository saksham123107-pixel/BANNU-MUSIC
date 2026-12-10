/** The track list — the element users spend the most time looking at. */
import { player, type PlayerSnapshot } from "../core/player";
import { artBox, audioTag, openTrackAddDialog, toast } from "./ui";
import { escapeHtml, h } from "../lib/dom";
import { providerLabel } from "../lib/format";
import { icon } from "../lib/icons";
import { api } from "../lib/ipc";
import type { Track } from "../lib/types";

export interface TrackListOptions {
  showArtwork?: boolean;
  showNumbers?: boolean;
  showProvider?: boolean;
  showAlbum?: boolean;
  context?: Track[];
  onRemove?: (track: Track) => void;
  emptyMessage?: string;
}

export class TrackList {
  readonly el: HTMLElement;
  private tracks: Track[];
  private opts: TrackListOptions;
  private activeId: string | null = null;
  private unsubscribe: (() => void) | null = null;
  private likedIds = new Set<string>();

  constructor(tracks: Track[], opts: TrackListOptions = {}) {
    this.tracks = tracks;
    this.opts = {
      showArtwork: true,
      showNumbers: true,
      showProvider: true,
      showAlbum: true,
      context: tracks,
      ...opts,
    };
    this.el = h("div", { class: "tracklist", role: "list" });
    this.render();
    this.unsubscribe = player.subscribe((snap) => this.onPlayer(snap));
    void this.loadLikes();
  }

  private async loadLikes(): Promise<void> {
    try {
      const likes = await api.likedTracks();
      this.likedIds = new Set(likes.map((t) => t.id));
      this.el.querySelectorAll<HTMLElement>("[data-like]").forEach((btn) => {
        const on = this.likedIds.has(btn.dataset.like ?? "");
        btn.classList.toggle("on", on);
        btn.setAttribute("aria-pressed", String(on));
        btn.title = on ? "Remove from Liked Songs" : "Add to Liked Songs";
      });
    } catch {
      /* likes are cosmetic here */
    }
  }

  destroy(): void {
    this.unsubscribe?.();
  }

  setTracks(tracks: Track[]): void {
    this.tracks = tracks;
    this.opts.context = tracks;
    this.render();
  }

  private onPlayer(snap: PlayerSnapshot): void {
    const id = snap.track?.id ?? null;
    if (id === this.activeId) {
      // The same row can go from playing to paused; the bars must stop without
      // a full re-render.
      const row = id ? this.el.querySelector<HTMLElement>(`.track-row[data-id="${CSS.escape(id)}"]`) : null;
      row?.classList.toggle("playing", snap.playing);
      return;
    }
    this.activeId = id;
    // The same track can legitimately appear twice on one page (e.g. Liked
    // songs and On this device). Every copy is marked `active` so the user can
    // see what is playing, but only the *first* gets the moving equaliser —
    // two animating rows for one song reads as a glitch.
    let animated = false;
    this.el.querySelectorAll<HTMLElement>(".track-row").forEach((row) => {
      const on = row.dataset.id === id;
      row.classList.toggle("active", on);
      const first = on && !animated;
      if (first) animated = true;
      row.classList.toggle("playing", first && snap.playing);
    });
  }

  private render(): void {
    this.el.replaceChildren();
    if (this.tracks.length === 0) {
      this.el.append(
        h(
          "div",
          { class: "state", html: `${icon("music", 36)}<p>${escapeHtml(this.opts.emptyMessage ?? "No tracks here yet")}</p>` },
        ),
      );
      return;
    }

    this.tracks.forEach((track, i) => {
      const playable = track.audio !== "unavailable";
      const row = h("div", { class: "track-row", role: "listitem", "data-id": track.id });
      row.tabIndex = 0;

      // number / play affordance
      const num = h("div", { class: "track-num" });
      const span = h("span", { class: "num", text: String(i + 1) });
      const playBtn = h("button", { class: "rowplay", "aria-label": `Play ${track.title}` });
      playBtn.innerHTML = icon("play", 14);
      if (playable) {
        playBtn.addEventListener("click", (ev) => {
          ev.stopPropagation();
          void player.playTrack(track, this.opts.context);
        });
      } else {
        playBtn.disabled = true;
        playBtn.style.opacity = "0.4";
        playBtn.title = track.reason ?? "Not streamable";
      }
      num.append(span, playBtn);

      // artwork + text
      const main = h("div", { class: "track-main" });
      if (this.opts.showArtwork) main.append(artBox(track));
      const text = h("div", { class: "track-text" });
      const titleRow = h("div", { class: "track-title" });
      titleRow.append(document.createTextNode(track.title));
      // Three bars that read as "this is the one playing". Rendered once per
      // row but only visible on `.active`; the animation is paused unless the
      // row is also `.playing`, so a paused track shows a still ghost.
      const eq = h("span", { class: "eq", "aria-hidden": "true" });
      eq.append(h("i"), h("i"), h("i"));
      titleRow.append(eq);
      if (track.explicit) {
        const e = h("span", { class: "tag", style: "font-size:9px;padding:1px 5px;", text: "E", title: "Explicit" });
        titleRow.append(e);
      }
      const sub = h("div", { class: "track-sub" });
      const bits: string[] = [];
      if (track.artist) bits.push(track.artist);
      if (this.opts.showAlbum && track.album) bits.push(track.album);
      if (this.opts.showProvider && track.provider !== "local") bits.push(providerLabel(track.provider));
      if (track.year) bits.push(String(track.year));
      sub.textContent = bits.join("  ·  ");
      text.append(titleRow, sub);
      main.append(text);

      // tags: audio kind + optional reason
      const tags = h("div", { class: "track-tags" });
      tags.innerHTML = audioTag(track.audio);
      if (track.audio === "unavailable" && track.reason) {
        tags.title = track.reason;
      }
      const dur = h("div", { class: "track-duration", text: track.durationMs ? formatTrackLength(track.durationMs) : "—" });

      // actions
      const actions = h("div", { class: "row-actions" });
      const likeBtn = h("button", {
        class: "icon-btn",
        "data-like": track.id,
        "aria-label": `Like ${track.title}`,
        title: "Add to Liked Songs",
      });
      likeBtn.innerHTML = icon("heart", 17);
      likeBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        const on = !likeBtn.classList.contains("on");
        likeBtn.classList.toggle("on", on);
        if (on) this.likedIds.add(track.id);
        else this.likedIds.delete(track.id);
        void api
          .setLike(track, on)
          .then(() => toast(on ? "Added to Liked Songs" : "Removed from Liked Songs", "success"))
          .catch((e: Error) => {
            likeBtn.classList.toggle("on", !on);
            toast(e.message, "error");
          });
      });

      const addBtn = h("button", { class: "icon-btn", "aria-label": "Add to playlist", title: "Add to playlist" });
      addBtn.innerHTML = icon("plus", 17);
      addBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        void addToPlaylistFlow(track);
      });

      const moreBtn = h("button", { class: "icon-btn", "aria-label": "More options", title: "More" });
      moreBtn.innerHTML = icon("more", 17);
      moreBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        void moreMenu(track, moreBtn);
      });

      actions.append(likeBtn, addBtn, moreBtn);
      if (this.opts.onRemove) {
        const rm = h("button", { class: "icon-btn", "aria-label": "Remove", title: "Remove" });
        rm.innerHTML = icon("trash", 17);
        rm.addEventListener("click", (ev) => {
          ev.stopPropagation();
          this.opts.onRemove?.(track);
        });
        actions.append(rm);
      }

      // 4 grid children only (number, main, tags, duration); actions is an
      // absolutely-positioned overlay so it can never wrap to a second row.
      row.append(num, main, tags, dur);
      row.append(actions);
      row.addEventListener("dblclick", () => {
        if (playable) void player.playTrack(track, this.opts.context);
      });
      row.addEventListener("click", (ev) => {
        if ((ev.target as HTMLElement).closest("button")) return;
        if (playable) void player.playTrack(track, this.opts.context);
        else toast(track.reason ?? "This track is not streamable right now", "error");
      });
      row.addEventListener("keydown", (ev) => {
        if (ev.key === "Enter" && playable) void player.playTrack(track, this.opts.context);
      });
      this.el.append(row);
    });

    if (this.activeId) {
      this.el.querySelector<HTMLElement>(`.track-row[data-id="${CSS.escape(this.activeId)}"]`)?.classList.add("active");
    }
  }
}

function formatTrackLength(ms: number): string {
  const total = Math.round(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

function addToPlaylistFlow(track: Track): void {
  openTrackAddDialog(track);
}

async function moreMenu(track: Track, anchor: HTMLElement): Promise<void> {
  const { closeMenu, openMenu } = await import("./menu");
  closeMenu();
  openMenu(anchor, [
    { label: "Play next", icon: "queue", run: () => { player.playNextUp(track); toast("Playing next"); } },
    { label: "Add to queue", icon: "plus", run: () => { player.enqueue(track); toast("Added to queue"); } },
    {
      label: "Download preview",
      icon: "download",
      disabled: track.audio !== "preview",
      hint: track.audio === "full" ? "Streaming only" : undefined,
      run: () => {
        void api
          .downloadTrack(track)
          .then(() => toast("Preview saved offline", "success"))
          .catch((e: Error) => toast(e.message, "error"));
      },
    },
    {
      label: "Copy provider id",
      icon: "info",
      run: () => {
        void navigator.clipboard?.writeText(track.id);
        toast("Copied");
      },
    },
  ]);
}

/** A compact two-line track row for queue panels and dense lists. */
export function compactTrackRow(track: Track, active: boolean, onClick: () => void, trailing?: HTMLElement): HTMLElement {
  const row = h("div", { class: `queue-item ${active ? "active" : ""}` });
  const main = h("div", { class: "qi-main" });
  main.append(artBox(track, "qi-art"));
  const text = h("div", { class: "track-text" });
  text.innerHTML = `<div class="track-title">${escapeHtml(track.title)}</div><div class="track-sub">${escapeHtml(
    track.artist + (track.audio === "preview" ? " · 30s preview" : ""),
  )}</div>`;
  main.append(text);
  row.append(main);
  if (trailing) row.append(trailing);
  row.addEventListener("click", onClick);
  return row;
}

export function providerCount(tracks: Track[]): string {
  const set = new Set(tracks.map((t) => providerLabel(t.provider)));
  return [...set].join(" · ");
}

export function totalMinutes(tracks: Track[]): string {
  const ms = tracks.reduce((a, t) => a + (t.durationMs || 0), 0);
  const minutes = Math.round(ms / 60000);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} hr ${minutes % 60} min`;
}


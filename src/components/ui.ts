/** Small reusable UI pieces shared by all screens. */
import { artworkEl, escapeHtml, h } from "../lib/dom";
import { artworkFallback, initials, isLiveStream, toPlayableUrl } from "../lib/format";
import { icon } from "../lib/icons";
import { api } from "../lib/ipc";
import type { Track } from "../lib/types";

// ── toasts ────────────────────────────────────────────────────────────────
let toastHost: HTMLElement | null = null;

// Two, not three: a stream failure repeats per attempt, and a stack of
// identical pills covered the player controls on phones.
const TOAST_LIMIT = 2;

export function toast(message: string, kind: "info" | "error" | "success" = "info"): void {
  if (!toastHost) {
    toastHost = h("div", { class: "toast-host" });
    document.body.append(toastHost);
  }
  // A failing provider can emit the same message repeatedly; collapse duplicates
  // instead of stacking identical pills over the content.
  const existing = [...toastHost.children].find(
    (c) => (c as HTMLElement).dataset.message === message,
  ) as HTMLElement | undefined;
  if (existing) {
    existing.classList.remove("bump");
    void existing.offsetWidth;
    existing.classList.add("bump");
    return;
  }
  const el = h("div", { class: `toast ${kind === "info" ? "" : kind}`, text: message });
  el.dataset.message = message;
  toastHost.append(el);
  // Errors preempt older info pills rather than queueing behind them: when a
  // source is unreachable, that is the only message worth the space.
  if (kind === "error") {
    for (const child of [...toastHost.children]) {
      if (child !== el && !child.classList.contains("error")) child.remove();
    }
  }
  while (toastHost.children.length > TOAST_LIMIT) toastHost.firstElementChild?.remove();
  setTimeout(() => {
    el.style.transition = "opacity .3s ease, transform .3s ease";
    el.style.opacity = "0";
    el.style.transform = "translateY(8px)";
    setTimeout(() => el.remove(), 320);
  }, kind === "error" ? 4200 : 2400);
}

// ── modal ─────────────────────────────────────────────────────────────────
let modalScrim: HTMLElement | null = null;

export function closeModal(): void {
  modalScrim?.remove();
  modalScrim = null;
}

export function openModal(title: string, description: string, body: HTMLElement): void {
  closeModal();
  const scrim = h("div", { class: "modal-scrim" });
  const box = h(
    "div",
    { class: "modal", role: "dialog", "aria-modal": "true", "aria-label": title },
    h("h2", { text: title }),
    h("p", { text: description }),
    body,
  );
  scrim.append(box);
  scrim.addEventListener("click", (ev) => {
    if (ev.target === scrim) closeModal();
  });
  document.body.append(scrim);
  modalScrim = scrim;
  const firstInput = box.querySelector<HTMLInputElement>("input");
  setTimeout(() => firstInput?.focus(), 40);
}

// ── state blocks ──────────────────────────────────────────────────────────
export function emptyState(title: string, body: string, action?: HTMLElement): HTMLElement {
  const el = h("div", { class: "state" });
  el.innerHTML = `${icon("music", 40)}<h3>${escapeHtml(title)}</h3><p>${escapeHtml(body)}</p>`;
  if (action) el.append(action);
  return el;
}

export function errorState(title: string, body: string, retry?: () => void): HTMLElement {
  const el = h("div", { class: "state error" });
  el.innerHTML = `${icon("wifiOff", 40)}<h3>${escapeHtml(title)}</h3><p>${escapeHtml(body)}</p>`;
  if (retry) {
    const btn = h("button", { class: "btn" });
    btn.innerHTML = `${icon("refresh", 16)}<span>Try again</span>`;
    btn.addEventListener("click", retry);
    el.append(btn);
  }
  return el;
}

export function loadingState(label = "Loading"): HTMLElement {
  const el = h("div", { class: "state" });
  el.innerHTML = `<div class="spinner"></div><p>${escapeHtml(label)}…</p>`;
  return el;
}

export function skeletonRail(count = 6): HTMLElement {
  const rail = h("div", { class: "rail" });
  for (let i = 0; i < count; i++) {
    rail.append(h("div", { class: "skeleton", style: "height:206px;border-radius:16px;" }));
  }
  return rail;
}

export function skeletonRows(count = 8): HTMLElement {
  const wrap = h("div", { class: "grid", style: "gap:8px" });
  for (let i = 0; i < count; i++) {
    wrap.append(h("div", { class: "skeleton", style: "height:64px;border-radius:12px;" }));
  }
  return wrap;
}

// ── artwork ───────────────────────────────────────────────────────────────
/** The letters shown when a track has no cover. A radio station has no cover
 *  art and its "artist" is the country, so the station's own name is the
 *  identifying mark. */
function artInitials(track: Track): string {
  return initials(isLiveStream(track.provider) ? track.title : track.artist || track.title);
}

export function artBox(track: Track, cls = "track-art"): HTMLElement {
  // "artbox" supplies the fill behaviour the child artwork needs; callers that
  // pass an empty class used to get a zero-height box with the artwork bleeding
  // out as a thin strip.
  const wrap = h("div", { class: cls ? `artbox ${cls}` : "artbox" });
  wrap.append(
    artworkEl(
      track.artwork?.startsWith("localart:") ? null : track.artwork,
      `${track.title} artwork`,
      artworkFallback(track),
      artInitials(track),
    ),
  );
  if (track.artwork?.startsWith("localart:")) {
    // Local covers live outside the webview; fetch through the core.
    void api
      .localArtwork(track.id)
      .then((url) => {
        if (!url) return;
        wrap.replaceChildren(
          artworkEl(
            toPlayableUrl(url),
            `${track.title} artwork`,
            artworkFallback(track),
            artInitials(track),
          ),
        );
      })
      .catch(() => undefined);
  }
  return wrap;
}

/** Opens the "add to playlist" dialog for a track. */
export function openTrackAddDialog(track: Track): void {
  void (async () => {
    try {
      const playlists = await api.playlists();
      const body = h("div", { class: "grid", style: "gap:8px;max-height:42vh;overflow:auto;" });
      if (playlists.length === 0) {
        body.append(h("p", { class: "muted small", text: "No playlists yet — create one below." }));
      }
      for (const p of playlists) {
        const btn = h("button", { class: "btn", style: "justify-content:flex-start;gap:10px;" });
        btn.innerHTML = `${icon("list", 16)}<span>${escapeHtml(p.name)}</span><span class="spacer"></span><span class="muted small">${p.trackCount}</span>`;
        btn.addEventListener("click", () => {
          void api
            .addToPlaylist(p.id, track)
            .then(() => {
              toast(`Added to ${p.name}`, "success");
              closeModal();
            })
            .catch((e: Error) => toast(e.message, "error"));
        });
        body.append(btn);
      }

      const input = h("input", { class: "input", placeholder: "New playlist name", type: "text" });
      const create = h("button", { class: "btn primary" });
      create.innerHTML = `${icon("plus", 16)}<span>Create</span>`;
      create.addEventListener("click", () => {
        const name = input.value.trim();
        if (!name) return;
        void api
          .createPlaylist(name)
          .then((created) => api.addToPlaylist(created.id, track))
          .then(() => {
            toast("Playlist created", "success");
            closeModal();
          })
          .catch((e: Error) => toast(e.message, "error"));
      });

      openModal(
        "Add to playlist",
        track.title,
        h("div", {}, body, h("div", { class: "row", style: "margin-top:14px" }, input, create)),
      );
    } catch (e) {
      toast((e as Error).message, "error");
    }
  })();
}

export function audioTag(kind: Track["audio"] | string): string {
  if (kind === "full") return `<span class="tag full" title="Full-length licensed stream">Full</span>`;
  if (kind === "preview") return `<span class="tag preview" title="Official 30-second preview">30s</span>`;
  if (kind === "local") return `<span class="tag local" title="On this device">Local</span>`;
  return "";
}

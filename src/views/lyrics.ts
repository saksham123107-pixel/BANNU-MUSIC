import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, loadingState } from "../components/ui";
import { artBox } from "../components/ui";
import { pageHead } from "./helpers";
import { player, type PlayerSnapshot } from "../core/player";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

/**
 * Lyrics. Only shown when they genuinely exist: either the local file's own
 * USLT/©lyr tag or a real LRCLIB row. Nothing is fabricated, and a miss says so.
 */
export async function lyricsView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  const head = pageHead(
    "Lyrics",
    "Lyrics",
    "Time-synced lyrics from LRCLIB for streamed tracks, and embedded lyrics for your own files.",
  );
  root.append(head);

  const header = h("div", { class: "row", style: "gap:16px;margin-bottom:24px" });
  const body = h("div", { class: "lyrics-view" });
  root.append(header, body);

  const load = async (snap: PlayerSnapshot) => {
    const track = snap.track;
    header.replaceChildren();
    if (!track) {
      body.replaceChildren(emptyState("Nothing playing", "Start a song, then open lyrics."));
      return;
    }
    header.append(artBox(track, "track-art"));
    const meta = h("div", {});
    meta.innerHTML = `<div class="track-title" style="font-size:17px">${escapeHtml(track.title)}</div>
      <div class="track-sub">${escapeHtml(track.artist)}</div>`;
    header.append(meta);

    body.replaceChildren(loadingState("Looking for lyrics"));
    try {
      const res = await api.lyrics(track);
      body.replaceChildren();
      const synced = res.synced ?? [];
      if (synced.length > 0) {
        // Same timed-line treatment as the player's sidecar pane, larger type
        // here because the whole page is devoted to the words.
        const wrap = h("div", { class: "lyrics-synced lyrics-synced-page" });
        const lines: Array<{ at: number; el: HTMLElement }> = [];
        for (const line of synced) {
          const el = h("p", { class: "lyric-line", text: line.text || "\u00a0" });
          wrap.append(el);
          lines.push({ at: line.timeMs, el });
        }
        const src = h("div", { class: "small muted", style: "margin-top:22px" });
        src.innerHTML = `${icon("info", 14)} <span>Synced lyrics from ${escapeHtml(res.source)}</span>`;
        body.append(wrap, src);

        let active = -1;
        const paint = (ms: number) => {
          let idx = -1;
          for (let i = 0; i < lines.length; i += 1) {
            if (lines[i].at <= ms + 120) idx = i;
            else break;
          }
          if (idx === active) return;
          if (active >= 0) lines[active].el.classList.remove("active");
          active = idx;
          if (idx >= 0) lines[idx].el.classList.add("active");
        };
        paint(player.snapshot().currentMs);
        ticker.subscribe(paint);
      } else if (res.text) {
        const p = h("div", { class: "lyrics-text", text: res.text });
        const src = h("div", { class: "small muted", style: "margin-top:22px" });
        src.innerHTML = `${icon("info", 14)} <span>Source: ${escapeHtml(res.source)}</span>`;
        body.append(p, src);
      } else {
        body.append(
          emptyState("No lyrics for this track", res.note ?? "This track has no lyrics available."),
        );
      }
    } catch (err) {
      body.replaceChildren(emptyState("Lyrics unavailable", (err as Error).message));
    }
  };

  let tickerCleanups: Array<() => void> = [];
  const ticker = {
    subscribe: (fn: (ms: number) => void) => {
      const off = player.subscribe((snap) => fn(snap.currentMs));
      tickerCleanups.push(off);
    },
  };
  let lastId: string | null = null;
  const unsub = player.subscribe((snap) => {
    if (snap.track?.id === lastId) return;
    lastId = snap.track?.id ?? null;
    for (const off of tickerCleanups) off();
    tickerCleanups = [];
    void load(snap);
  });
  (root as unknown as { __cleanup: () => void }).__cleanup = () => {
    unsub();
    for (const off of tickerCleanups) off();
  };
  void ctx;
  return root;
}

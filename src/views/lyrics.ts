import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, loadingState } from "../components/ui";
import { artBox } from "../components/ui";
import { pageHead } from "./helpers";
import { player, type PlayerSnapshot } from "../core/player";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

/**
 * Lyrics. Only shown when they genuinely exist — from the local file's own
 * USLT/©lyr tag. No provider lyrics are fabricated or scraped.
 */
export async function lyricsView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  const head = pageHead("Lyrics", "Lyrics", "Embedded lyrics from your local files. Streamed lyrics need a licensed lyrics provider.");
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
      if (res.text) {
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

  let lastId: string | null = null;
  const unsub = player.subscribe((snap) => {
    if (snap.track?.id === lastId) return;
    lastId = snap.track?.id ?? null;
    void load(snap);
  });
  (root as unknown as { __cleanup: () => void }).__cleanup = unsub;
  void ctx;
  return root;
}

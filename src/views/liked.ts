import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, loadingState } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead, runLoad } from "./helpers";
import { player } from "../core/player";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

export function likedView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  root.append(pageHead("Your music", "Liked songs", "Everything you have hearted, across every provider."));
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading likes"));

  const load = (): void => {
    body.replaceChildren(loadingState("Loading likes"));
    runLoad<Awaited<ReturnType<typeof api.likedTracks>>>({
      fetch: () => api.likedTracks(),
      isCurrent: ctx.isCurrent,
      onResult: (tracks) => {
        body.replaceChildren();
        if (tracks.length === 0) {
          body.append(emptyState("No liked songs yet", "Tap the heart on any track and it lands here."));
          return;
        }
        const bar = h("div", { class: "row", style: "margin-bottom:16px;gap:10px;flex-wrap:wrap" });
        const playAll = h("button", { class: "btn primary" });
        playAll.innerHTML = `${icon("play", 16)}<span>Play all (${tracks.length})</span>`;
        playAll.addEventListener("click", () => void player.playQueue(tracks));
        const shuffle = h("button", { class: "btn" });
        shuffle.innerHTML = `${icon("shuffle", 16)}<span>Shuffle</span>`;
        shuffle.addEventListener("click", () => {
          void player.playQueue(tracks, 0, { shuffle: true });
        });
        bar.append(playAll, shuffle);
        body.append(bar, new TrackList(tracks, { context: tracks }).el);
      },
      onError: (message, retry) =>
        body.replaceChildren(errorState("Could not load liked songs", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(errorState("Library is slow to answer", "The database did not respond in time.", retry)),
      timeoutMs: 12_000,
    });
  };

  void load();
  return root;
}

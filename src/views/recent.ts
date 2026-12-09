import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, loadingState } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead, runLoad } from "./helpers";
import { closeModal, openModal, toast } from "../components/ui";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

export function recentlyPlayedView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  const head = pageHead("History", "Recently played", "Your own listening history, stored locally and never uploaded.");
  root.append(head);
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading history"));

  const load = (): void => {
    body.replaceChildren(loadingState("Loading history"));
    runLoad<Awaited<ReturnType<typeof api.recentlyPlayed>>>({
      fetch: () => api.recentlyPlayed(),
      isCurrent: ctx.isCurrent,
      onResult: (tracks) => {
        body.replaceChildren();
        if (tracks.length === 0) {
          body.append(emptyState("Nothing played yet", "Play a track and it will appear here."));
          return;
        }
        const clear = h("button", { class: "btn", style: "margin-bottom:16px" });
        clear.innerHTML = `${icon("trash", 16)}<span>Clear history</span>`;
        clear.addEventListener("click", () => {
          const confirm = h("button", { class: "btn danger", text: "Clear history" });
          confirm.addEventListener("click", () => {
            void api
              .clearHistory()
              .then(() => {
                closeModal();
                toast("History cleared");
                ctx.navigate("recent");
              })
              .catch((e: Error) => toast(e.message, "error"));
          });
          openModal(
            "Clear listening history?",
            "This only deletes the local history list. Likes and playlists stay.",
            h("div", { class: "modal-actions" }, confirm),
          );
        });
        body.append(clear, new TrackList(tracks, { context: tracks }).el);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load history", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(errorState("History is slow to answer", "The database did not respond in time.", retry)),
      timeoutMs: 12_000,
    });
  };

  void load();
  return root;
}

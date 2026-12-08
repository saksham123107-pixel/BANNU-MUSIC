import { h } from "../lib/dom";
import { pageHead } from "./helpers";
import { icon } from "../lib/icons";
import { compactTrackRow } from "../components/tracklist";
import { emptyState } from "../components/ui";
import { player, type PlayerSnapshot } from "../core/player";
import type { RouteContext } from "../router";

export async function queueView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(pageHead("Up next", "Queue", "Reorder your listening by removing what you do not want next."));
  const bar = h("div", { class: "row", style: "margin-bottom:16px;gap:10px;flex-wrap:wrap" });
  const clear = h("button", { class: "btn" });
  clear.innerHTML = `${icon("trash", 16)}<span>Clear queue</span>`;
  clear.addEventListener("click", () => player.clearQueue());
  const shuffleBtn = h("button", { class: "btn" });
  shuffleBtn.innerHTML = `${icon("shuffle", 16)}<span>Toggle shuffle</span>`;
  shuffleBtn.addEventListener("click", () => player.setShuffle(!player.snapshot().shuffle));
  bar.append(clear, shuffleBtn);
  root.append(bar);

  const body = h("div", { class: "tracklist" });
  root.append(body);

  const render = (snap: PlayerSnapshot) => {
    const signature = `${snap.queue.map((t) => t.id).join("|")}#${snap.index}`;
    if ((root as unknown as { __sig?: string }).__sig === signature) return;
    (root as unknown as { __sig?: string }).__sig = signature;
    body.replaceChildren();
    if (snap.queue.length === 0) {
      body.append(emptyState("The queue is empty", "Play an album, playlist or search result to fill it."));
      return;
    }
    const removeBtn = (i: number) => {
      const b = h("button", { class: "icon-btn", "aria-label": "Remove" });
      b.innerHTML = icon("close", 15);
      b.addEventListener("click", (ev) => {
        ev.stopPropagation();
        player.removeFromQueue(i);
      });
      return b;
    };
    snap.queue.forEach((track, i) => {
      if (i === snap.index) body.append(h("div", { class: "nav-label", text: "Now playing", style: "padding:10px 14px 2px" }));
      if (i === snap.index + 1) body.append(h("div", { class: "nav-label", text: "Next up", style: "padding:10px 14px 2px" }));
      body.append(
        compactTrackRow(track, i === snap.index, () => void player.setQueue(snap.queue, i), removeBtn(i)),
      );
    });
  };

  const unsub = player.subscribe(render);
  (root as unknown as { __cleanup: () => void }).__cleanup = unsub;
  void ctx;
  return root;
}

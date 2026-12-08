import { h } from "../lib/dom";
import { pageHead } from "./helpers";
import { icon } from "../lib/icons";
import { artBox } from "../components/ui";
import { player, type PlayerSnapshot } from "../core/player";
import { escapeHtml } from "../lib/dom";
import type { RouteContext } from "../router";

/** The full player is also a route, so it can be linked and backed out of. */
export async function fullPlayerView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", { class: "fullplayer-route" });
  root.append(pageHead("Player", "Now playing", "Tap any artwork in the player bar to open the immersive view."));

  const stage = h("div", { style: "display:flex;flex-direction:column;align-items:center;gap:20px;max-width:520px;margin:0 auto;padding-bottom:40px" });
  root.append(stage);

  const art = h("div", { style: "width:min(360px,72vw);aspect-ratio:1;border-radius:24px;overflow:hidden;box-shadow:0 40px 90px -40px #000" });
  const title = h("div", { style: "font-size:26px;font-weight:800;letter-spacing:-.02em;text-align:center" });
  const artist = h("div", { class: "muted", style: "text-align:center" });
  const controls = h("div", { class: "row", style: "gap:18px;justify-content:center;margin-top:8px" });

  const playBtn = h("button", { class: "tbtn big", style: "width:64px;height:64px" });
  playBtn.innerHTML = icon("play", 28);
  playBtn.addEventListener("click", () => void player.toggle());
  const prev = h("button", { class: "tbtn" });
  prev.innerHTML = icon("prev", 26);
  prev.addEventListener("click", () => void player.previous());
  const next = h("button", { class: "tbtn" });
  next.innerHTML = icon("next", 26);
  next.addEventListener("click", () => void player.next());
  const shuffle = h("button", { class: "tbtn" });
  shuffle.innerHTML = icon("shuffle", 22);
  shuffle.addEventListener("click", () => player.setShuffle(!player.snapshot().shuffle));
  controls.append(shuffle, prev, playBtn, next);

  const openOverlay = h("button", { class: "btn" });
  openOverlay.innerHTML = `${icon("expand", 16)}<span>Open full screen player</span>`;
  openOverlay.addEventListener("click", () => ctx.shell.openFullPlayer());

  stage.append(art, title, artist, controls, openOverlay);

  const unsub = player.subscribe((snap: PlayerSnapshot) => {
    const t = snap.track;
    if (!t) {
      art.replaceChildren();
      title.textContent = "Nothing playing";
      artist.textContent = "";
      playBtn.disabled = true;
      return;
    }
    art.replaceChildren(artBox(t, ""));
    title.textContent = t.title;
    artist.innerHTML = `${escapeHtml(t.artist)}${snap.kind === "preview" ? ` · <span class="tag preview">30s preview</span>` : ""}`;
    playBtn.innerHTML = snap.loading ? `<div class="spinner"></div>` : icon(snap.playing ? "pause" : "play", 28);
    shuffle.classList.toggle("on", snap.shuffle);
  });
  (root as unknown as { __cleanup: () => void }).__cleanup = unsub;
  return root;
}

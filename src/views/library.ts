import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, loadingState } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead } from "./helpers";
import { player } from "../core/player";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

/** Music Library — a hub that links the collections and shows a combined view. */
export async function libraryView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead("Your music", "Music library", "Everything you own and everything you saved, in one place."),
  );

  const tiles = h("div", { class: "grid cards", style: "margin-bottom:30px" });
  const entries: Array<{ label: string; icon: string; route: string; hint: string }> = [
    { label: "Liked songs", icon: "heart", route: "liked", hint: "Hearted tracks" },
    { label: "Playlists", icon: "list", route: "playlists", hint: "Collections you built" },
    { label: "Local files", icon: "folder", route: "local", hint: "Music on this device" },
    { label: "Downloads", icon: "download", route: "downloads", hint: "Saved previews" },
    { label: "Recently played", icon: "clock", route: "recent", hint: "Listening history" },
    { label: "Artists", icon: "mic", route: "artists", hint: "Names you follow" },
    { label: "Albums", icon: "disc", route: "albums", hint: "Records to open" },
    { label: "New releases", icon: "sparkles", route: "new", hint: "Fresh this year" },
  ];
  for (const e of entries) {
    const tile = h("button", { class: "card", style: "min-height:112px;display:flex;flex-direction:column;justify-content:center;gap:4px" });
    tile.innerHTML = `<span style="color:var(--violet-bright)">${icon(e.icon, 26)}</span>
      <span class="title" style="margin-top:8px">${e.label}</span>
      <span class="meta">${e.hint}</span>`;
    tile.addEventListener("click", () => ctx.navigate(e.route));
    tiles.append(tile);
  }
  root.append(tiles);

  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading your library"));

  try {
    const [liked, local, playlists] = await Promise.all([
      api.likedTracks(),
      api.localTracks(undefined, 300),
      api.playlists(),
    ]);
    body.replaceChildren();

    if (local.length > 0) {
      const bar = h("div", { class: "row", style: "margin-bottom:16px" });
      const playAll = h("button", { class: "btn primary" });
      playAll.innerHTML = `${icon("play", 16)}<span>Play local files</span>`;
      playAll.addEventListener("click", () => void player.playQueue(local));
      bar.append(playAll);
      body.append(
        h("section", { class: "shelf" },
          h("div", { class: "shelf-head" }, h("h2", { text: `On this device (${local.length})` })),
          bar,
          new TrackList(local, { context: local, showProvider: false }).el,
        ),
      );
    }

    if (liked.length > 0) {
      body.append(
        h("section", { class: "shelf" },
          h("div", { class: "shelf-head" }, h("h2", { text: "Liked songs" })),
          new TrackList(liked.slice(0, 30), { context: liked }).el,
        ),
      );
    }

    if (playlists.length > 0) {
      body.append(
        h("section", { class: "shelf" },
          h("div", { class: "shelf-head" }, h("h2", { text: "Playlists" })),
          h("div", { class: "row wrap" }, ...playlists.map((p) => {
            const b = h("button", { class: "btn", text: `${p.name} · ${p.trackCount}` });
            b.addEventListener("click", () => ctx.navigate("playlist", p.id));
            return b;
          })),
        ),
      );
    }

    if (liked.length === 0 && local.length === 0 && playlists.length === 0) {
      body.append(
        emptyState(
          "Your library is empty",
          "Like a song, create a playlist, or add a folder of music from Local Music to get started.",
        ),
      );
    }
  } catch (err) {
    body.replaceChildren(errorState("Could not load your library", (err as Error).message, () => void ctx.navigate("library")));
  }
  return root;
}

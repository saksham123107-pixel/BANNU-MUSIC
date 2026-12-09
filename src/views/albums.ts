import { api } from "../lib/ipc";
import { artworkEl, escapeHtml, h } from "../lib/dom";
import { emptyState, errorState, loadingState, skeletonRows, toast } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { albumCard, pageHead, runLoad } from "./helpers";
import { artworkFallback, initials } from "../lib/format";
import { icon } from "../lib/icons";
import { player } from "../core/player";
import type { RouteContext } from "../router";

export function albumsView(ctx: RouteContext): HTMLElement | Promise<HTMLElement> {
  // Detail pages construct quickly from a single provider call and are awaited
  // by the router; the index paints instantly and fills itself in.
  if (ctx.param) return albumDetail(ctx, ctx.param);

  const root = h("div", {});
  root.append(pageHead("Albums", "Albums", "Full-length records from the catalogues, newest and most relevant first."));
  const body = h("div", {});
  root.append(body);
  body.append(skeletonRows(6));

  const load = (): void => {
    body.replaceChildren(skeletonRows(6));
    runLoad<Awaited<ReturnType<typeof api.search>>[]>({
      fetch: () =>
        Promise.all([
          api.search(`albums ${new Date().getFullYear()}`, 24),
          api.search("bollywood albums", 24),
          api.search("classic albums", 24),
        ]),
      isCurrent: ctx.isCurrent,
      onResult: (seeds) => {
        const map = new Map<string, (typeof seeds)[0]["albums"][number]>();
        for (const res of seeds) {
          for (const a of res.albums) {
            if (!map.has(a.title.toLowerCase())) map.set(a.title.toLowerCase(), a);
          }
        }
        body.replaceChildren();
        const albums = [...map.values()];
        if (albums.length === 0) {
          body.append(
            emptyState("No albums returned", "The providers returned no albums for the discovery queries."),
          );
          return;
        }
        const grid = h("div", { class: "grid album-cards" });
        for (const a of albums) grid.append(albumCard(a, (x) => ctx.navigate("album", x.id)));
        body.append(grid);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load albums", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Providers are not responding", "The album catalogue did not answer in time.", retry),
        ),
    });
  };

  void load();
  return root;
}

async function albumDetail(ctx: RouteContext, albumId: string): Promise<HTMLElement> {
  const root = h("div", {});
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading album"));

  try {
    const [album, tracks] = await api.albumTracks(albumId);
    body.replaceChildren();
    const head = h("div", { class: "page-head", style: "display:flex;align-items:flex-end;gap:24px;flex-wrap:wrap" });
    // Same artwork path as every other surface, so the hero gets the seeded
    // gradient + initials fallback instead of a bare hard-coded gradient.
    const art = h("div", { class: "detail-art" });
    art.append(
      artworkEl(
        album.artwork,
        `${album.title} artwork`,
        artworkFallback({ title: album.title, artist: album.artist }),
        initials(album.title),
      ),
    );
    const info = h("div", {});
    info.innerHTML = `<div class="eyebrow">Album</div>
      <h1 style="margin:6px 0 8px">${escapeHtml(album.title)}</h1>
      <p style="margin:0">${escapeHtml(album.artist)}${album.year ? ` · ${album.year}` : ""} · ${tracks.length} tracks</p>`;
    // An album page that cannot start the album is a dead end — play and
    // shuffle belong here, not only inside the track list.
    const actions = h("div", { class: "detail-actions" });
    const playAll = h("button", { class: "btn primary" });
    playAll.innerHTML = `${icon("play", 15)}<span>Play album</span>`;
    playAll.addEventListener("click", () => {
      const playable = tracks.filter((t) => t.audio !== "unavailable");
      if (playable.length === 0) {
        toast("Nothing on this album is streamable right now", "error");
        return;
      }
      player.setShuffle(false);
      void player.playTrack(playable[0], playable);
    });
    const shuffleAll = h("button", { class: "btn" });
    shuffleAll.innerHTML = `${icon("shuffle", 15)}<span>Shuffle</span>`;
    shuffleAll.addEventListener("click", () => {
      const playable = tracks.filter((t) => t.audio !== "unavailable");
      if (playable.length === 0) {
        toast("Nothing on this album is streamable right now", "error");
        return;
      }
      player.setShuffle(true);
      void player.playTrack(playable[Math.floor(Math.random() * playable.length)], playable);
    });
    if (tracks.length > 0) actions.append(playAll, shuffleAll);
    info.append(actions);

    head.append(art, info);
    body.append(head);

    if (tracks.length === 0) {
      body.append(emptyState("No tracks in this album", "The provider has metadata but no playable tracks."));
      return root;
    }
    body.append(new TrackList(tracks, { context: tracks }).el);
  } catch (err) {
    body.replaceChildren(
      errorState("Could not load this album", (err as Error).message, () => void ctx.navigate("albums")),
    );
  }
  return root;
}

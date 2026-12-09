import { api } from "../lib/ipc";
import { artworkEl, escapeHtml, h } from "../lib/dom";
import { emptyState, loadingState, errorState, skeletonRows, toast } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { artistCard, pageHead, runLoad } from "./helpers";
import type { RouteContext } from "../router";
import type { Artist } from "../lib/types";
import { artworkFallback, initials } from "../lib/format";
import { icon } from "../lib/icons";
import { player } from "../core/player";

/** Artists index (from a discovery search) or a single artist page. */
export function artistsView(ctx: RouteContext): HTMLElement | Promise<HTMLElement> {
  if (ctx.param) return artistDetail(ctx, ctx.param);

  const root = h("div", {});
  root.append(
    pageHead("Artists", "Artists", "Recognised names across every provider. Open one to hear their catalogue."),
  );
  const body = h("div", {});
  root.append(body);
  body.append(skeletonRows(6));

  const load = (): void => {
    body.replaceChildren(skeletonRows(6));
    runLoad<Awaited<ReturnType<typeof api.search>>[]>({
      fetch: () =>
        Promise.all([
          api.search("popular artists", 20),
          api.search("bollywood singers", 20),
          api.search("indie artists", 20),
        ]),
      isCurrent: ctx.isCurrent,
      onResult: (seeds) => {
        const map = new Map<string, Artist>();
        for (const res of seeds) {
          for (const a of res.artists) {
            const key = a.name.toLowerCase();
            if (!map.has(key) || (!map.get(key)!.image && a.image)) map.set(key, a);
          }
        }
        const artists = [...map.values()].sort((a, b) => (b.followers ?? 0) - (a.followers ?? 0));
        body.replaceChildren();
        if (artists.length === 0) {
          body.append(
            emptyState("No artists returned", "The providers did not return artist data for the discovery queries."),
          );
          return;
        }
        const grid = h("div", { class: "grid cards" });
        for (const a of artists) grid.append(artistCard(a, (x) => ctx.navigate("artist", x.id)));
        body.append(grid);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load artists", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Providers are not responding", "The artist index did not answer in time.", retry),
        ),
    });
  };

  void load();
  return root;
}

async function artistDetail(ctx: RouteContext, artistId: string): Promise<HTMLElement> {
  const root = h("div", {});
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading artist"));

  try {
    const tracks = await api.artistTracks(artistId);
    const name = tracks[0]?.artist ?? "Artist";
    body.replaceChildren();
    const head = h("div", { class: "page-head", style: "display:flex;align-items:flex-end;gap:22px;flex-wrap:wrap" });
    const art = h("div", { class: "detail-art round" });
    art.append(
      artworkEl(null, `${name} photo`, artworkFallback({ title: name, artist: "" }), initials(name)),
    );
    const info = h("div", {});
    info.innerHTML = `<div class="eyebrow">Artist</div><h1 style="margin:6px 0 8px">${escapeHtml(name)}</h1>
      <p style="margin:0">${tracks.length} tracks available · ${tracks.filter((t) => t.audio === "full").length} full songs</p>`;
    const actions = h("div", { class: "detail-actions" });
    const playAll = h("button", { class: "btn primary" });
    playAll.innerHTML = `${icon("play", 15)}<span>Play artist</span>`;
    playAll.addEventListener("click", () => {
      const playable = tracks.filter((t) => t.audio !== "unavailable");
      if (playable.length === 0) {
        toast("Nothing by this artist is streamable right now", "error");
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
        toast("Nothing by this artist is streamable right now", "error");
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
      body.append(emptyState("No tracks", "This provider returned no tracks for the artist."));
      return root;
    }
    body.append(new TrackList(tracks, { context: tracks }).el);
  } catch (err) {
    body.replaceChildren(
      errorState("Could not load this artist", (err as Error).message, () => void ctx.navigate("artists")),
    );
  }
  return root;
}

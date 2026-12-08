import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, loadingState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { artistCard, pageHead } from "./helpers";
import type { RouteContext } from "../router";
import type { Artist } from "../lib/types";

/** Artists index (from a discovery search) or a single artist page. */
export async function artistsView(ctx: RouteContext): Promise<HTMLElement> {
  if (ctx.param) return artistDetail(ctx, ctx.param);

  const root = h("div", {});
  root.append(
    pageHead("Artists", "Artists", "Recognised names across every provider. Open one to hear their catalogue."),
  );
  const body = h("div", {});
  root.append(body);
  body.append(skeletonRows(6));

  try {
    const seeds = await Promise.all([
      api.search("popular artists", 20),
      api.search("bollywood singers", 20),
      api.search("indie artists", 20),
    ]);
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
      body.append(emptyState("No artists returned", "The providers did not return artist data for the discovery queries."));
      return root;
    }
    const grid = h("div", { class: "grid cards" });
    for (const a of artists) grid.append(artistCard(a, (x) => ctx.navigate("artist", x.id)));
    body.append(grid);
  } catch (err) {
    body.replaceChildren(errorState("Could not load artists", (err as Error).message, () => void ctx.navigate("artists")));
  }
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
    const art = h("div", {
      style: "width:150px;height:150px;border-radius:50%;flex-shrink:0;background:linear-gradient(135deg,#4c1d95,#be185d);display:grid;place-items:center;font-size:42px;font-weight:800;box-shadow:0 30px 60px -30px #000",
    });
    art.textContent = name.slice(0, 1).toUpperCase();
    const info = h("div", {});
    info.innerHTML = `<div class="eyebrow">Artist</div><h1 style="margin:6px 0 8px">${escapeHtml(name)}</h1>
      <p style="margin:0">${tracks.length} tracks available · ${tracks.filter((t) => t.audio === "full").length} full songs</p>`;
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

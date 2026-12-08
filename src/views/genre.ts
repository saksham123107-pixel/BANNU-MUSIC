import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead, GENRES } from "./helpers";
import type { RouteContext } from "../router";

export async function genreView(ctx: RouteContext): Promise<HTMLElement> {
  const genre = ctx.param ?? GENRES[0];
  const root = h("div", {});
  root.append(pageHead("Language & genre", genre, `Popular ${genre} tracks from the providers, refreshed live.`));

  const tabs = h("div", { class: "tabs", style: "margin-bottom:20px;flex-wrap:wrap" });
  for (const g of GENRES) {
    const t = h("button", { class: `tab ${g.toLowerCase() === genre.toLowerCase() ? "active" : ""}`, text: g });
    t.addEventListener("click", () => ctx.navigate("genre", g));
    tabs.append(t);
  }
  const body = h("div", {});
  root.append(tabs, body);
  body.append(skeletonRows(10));

  const load = async () => {
    body.replaceChildren(skeletonRows(10));
    try {
      const tracks = await api.byGenre(genre, 60);
      body.replaceChildren();
      if (tracks.length === 0) {
        body.append(emptyState(`Nothing in ${genre}`, "No provider returned tracks for this genre right now."));
        return;
      }
      body.append(new TrackList(tracks, { context: tracks }).el);
    } catch (err) {
      body.replaceChildren(errorState("Could not load this genre", (err as Error).message, load));
    }
  };
  await load();
  return root;
}

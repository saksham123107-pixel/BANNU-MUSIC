import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead, trackCountLabel } from "./helpers";
import type { RouteContext } from "../router";

export async function trendingView(_ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead(
      "Trending",
      "What the world is playing",
      "Live charts and trending tracks from every connected provider, merged and de-duplicated.",
    ),
  );
  const meta = h("div", { class: "small muted", style: "margin-bottom:14px" });
  const body = h("div", {});
  root.append(meta, body);
  body.append(skeletonRows(10));

  const load = async () => {
    body.replaceChildren(skeletonRows(10));
    try {
      const tracks = await api.trending(60);
      body.replaceChildren();
      if (tracks.length === 0) {
        body.append(
          emptyState("No trending data", "The providers returned no chart data. Check provider status in Settings."),
        );
        meta.textContent = "";
        return;
      }
      meta.textContent = trackCountLabel(tracks);
      const list = new TrackList(tracks, { context: tracks });
      body.append(list.el);
    } catch (err) {
      body.replaceChildren(errorState("Could not load trending", (err as Error).message, () => void load()));
    }
  };
  await load();
  return root;
}

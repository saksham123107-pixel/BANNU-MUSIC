import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead, runLoad, trackCountLabel } from "./helpers";
import type { RouteContext } from "../router";

export function trendingView(ctx: RouteContext): HTMLElement {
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

  const load = (): void => {
    body.replaceChildren(skeletonRows(10));
    meta.textContent = "";
    runLoad<Awaited<ReturnType<typeof api.trending>>>({
      fetch: () => api.trending(60),
      isCurrent: ctx.isCurrent,
      onResult: (tracks) => {
        body.replaceChildren();
        if (tracks.length === 0) {
          body.append(
            emptyState("No trending data", "The providers returned no chart data. Check provider status in Settings."),
          );
          return;
        }
        meta.textContent = trackCountLabel(tracks);
        body.append(new TrackList(tracks, { context: tracks }).el);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load trending", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Charts are not responding", "The chart request timed out after 20 seconds.", retry),
        ),
    });
  };

  void load();
  return root;
}

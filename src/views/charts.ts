import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { pageHead, renderShelf, runLoad } from "./helpers";
import type { RouteContext } from "../router";

const CHARTS: Array<{ title: string; sub: string; query: string }> = [
  { title: "India top 50", sub: "Hindi, Punjabi and regional", query: "top hits india 2026" },
  { title: "Global top 50", sub: "What the world plays", query: "global top hits 2026" },
  { title: "Bollywood charts", sub: "Bollywood", query: "bollywood hits 2026" },
  { title: "Punjabi charts", sub: "Punjabi", query: "punjabi hits 2026" },
  { title: "Tamil charts", sub: "Tamil", query: "tamil hits 2026" },
  { title: "Telugu charts", sub: "Telugu", query: "telugu hits 2026" },
  { title: "Independent", sub: "Indie / unsigned", query: "independent artists 2026" },
  { title: "Lo-Fi & chill", sub: "Background listening", query: "lofi chill beats" },
];

/** Charts: several chart queries run in parallel and stream into one page. */
export function chartsView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  root.append(
    pageHead(
      "Charts",
      "Top charts",
      "Live chart queries across every connected provider. Each row is a real catalogue query — nothing is a fixed or invented list.",
    ),
  );
  const body = h("div", {});
  root.append(body);
  body.append(skeletonRows(8));

  const load = (): void => {
    body.replaceChildren(skeletonRows(8));
    runLoad<Awaited<ReturnType<typeof api.search>>[]>({
      // All chart queries at once: one round trip instead of eight.
      fetch: () => Promise.all(CHARTS.map((c) => api.search(c.query, 20))),
      isCurrent: ctx.isCurrent,
      onResult: (results) => {
        body.replaceChildren();
        let rendered = 0;
        results.forEach((res, i) => {
          if (res.tracks.length === 0) return;
          rendered += 1;
          const meta = CHARTS[i];
          const shelf = renderShelf(
            {
              title: meta.title,
              subtitle: meta.sub,
              tracks: res.tracks,
              albums: [],
              artists: [],
            },
            {
              onAlbum: (a) => ctx.navigate("album", a.id),
              onArtist: (a) => ctx.navigate("artist", a.id),
            },
          );
          body.append(shelf);
        });
        if (rendered === 0) {
          body.append(
            emptyState(
              "No chart data",
              "No provider returned chart results. Check Settings → Providers for connection status.",
            ),
          );
        }
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load charts", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Charts are not responding", "The chart queries timed out after 20 seconds.", retry),
        ),
    });
  };

  void load();
  return root;
}

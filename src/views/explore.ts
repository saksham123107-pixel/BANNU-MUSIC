import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRail } from "../components/ui";
import { GENRES, genreChips, pageHead, renderShelf, runLoad } from "./helpers";
import type { RouteContext } from "../router";

/**
 * Explore paints its full chrome — heading, genre pills, language tiles and
 * skeleton rails — synchronously, then fills the rails in the background.
 *
 * It used to `await api.explore()` before returning, which meant the router
 * could not paint anything until six sequential provider fan-outs finished.
 * On a throttled connection that is the "infinite Loading…" screen.
 */
export function exploreView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  root.append(
    pageHead(
      "Explore",
      "Find your next favourite",
      "Charts, editorial picks and language feeds from every connected provider.",
    ),
  );
  root.append(genreChips((g) => ctx.navigate("genre", g)));

  // Language/mood grid: static, generated locally, never waits on a network.
  const langGrid = h("div", { class: "grid cards" });
  for (const genre of GENRES.slice(0, 10)) {
    const tile = h("button", {
      class: "card mood-tile",
      style: `background:linear-gradient(140deg,${gradientFor(genre)})`,
      "aria-label": `Browse ${genre}`,
    });
    tile.innerHTML = `<span>${genre}</span>`;
    tile.addEventListener("click", () => ctx.navigate("genre", genre));
    langGrid.append(tile);
  }
  root.append(
    h(
      "section",
      { class: "shelf" },
      h("div", { class: "shelf-head" }, h("h2", { text: "Browse by language & mood" })),
      langGrid,
    ),
  );

  const content = h("div", {});
  root.append(content);
  content.append(skeletonRail(4), skeletonRail(4));

  const load = (): void => {
    content.replaceChildren(skeletonRail(4), skeletonRail(4));
    runLoad<Awaited<ReturnType<typeof api.explore>>>({
      fetch: () => api.explore(),
      isCurrent: ctx.isCurrent,
      onResult: (shelves) => {
        content.replaceChildren();
        if (shelves.length === 0) {
          content.append(
            emptyState(
              "Nothing to explore yet",
              "The providers returned no discovery data. Check Settings → Providers for connection status.",
            ),
          );
          return;
        }
        for (const shelf of shelves) {
          content.append(
            renderShelf(shelf, {
              onAlbum: (a) => ctx.navigate("album", a.id),
              onArtist: (a) => ctx.navigate("artist", a.id),
            }),
          );
        }
      },
      onError: (message, retry) => {
        content.replaceChildren(errorState("Could not load Explore", message, retry));
      },
      onTimeout: (retry) => {
        content.replaceChildren(
          errorState(
            "Providers are not responding",
            "The music services did not answer within 20 seconds. Check your connection or Settings → Providers.",
            retry,
          ),
        );
      },
    });
  };

  void load();
  return root;
}

function gradientFor(seed: string): string {
  const palettes = [
    "#4c1d95, #be185d",
    "#0c4a6e, #6d28d9",
    "#78350f, #b91c1c",
    "#064e3b, #0e7490",
    "#581c87, #1e3a8a",
    "#831843, #4c1d95",
    "#164e63, #047857",
    "#7c2d12, #a21caf",
    "#1e1b4b, #0f766e",
    "#3b0764, #b45309",
  ];
  let hash = 0;
  for (const ch of seed) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
  return palettes[hash % palettes.length];
}

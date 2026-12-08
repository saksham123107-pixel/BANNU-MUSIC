import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRail } from "../components/ui";
import { GENRES, genreChips, pageHead, renderShelf } from "./helpers";
import type { RouteContext } from "../router";

export async function exploreView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead(
      "Explore",
      "Find your next favourite",
      "Charts, editorial picks and language feeds from every connected provider.",
    ),
  );
  root.append(genreChips((g) => ctx.navigate("genre", g)));

  const content = h("div", {});
  root.append(content);
  content.append(skeletonRail(5));

  const load = async () => {
    content.replaceChildren(skeletonRail(5));
    try {
      const shelves = await api.explore();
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
    } catch (err) {
      content.replaceChildren(errorState("Could not load Explore", (err as Error).message, () => void load()));
    }
  };

  // Language grid: a stable visual anchor even before the API answers.
  const langGrid = h("div", { class: "grid cards", style: "margin-bottom:34px" });
  for (const genre of GENRES.slice(0, 10)) {
    const tile = h("button", {
      class: "card",
      style: `aspect-ratio:1.5;display:flex;align-items:flex-end;padding:16px;background:linear-gradient(135deg,${gradientFor(
        genre,
      )})`,
    });
    tile.innerHTML = `<span style="font-size:17px;font-weight:750;letter-spacing:-.02em">${genre}</span>`;
    tile.addEventListener("click", () => ctx.navigate("genre", genre));
    langGrid.append(tile);
  }
  root.append(h("section", { class: "shelf" }, h("div", { class: "shelf-head" }, h("h2", { text: "Browse by language & mood" })), langGrid));

  await load();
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

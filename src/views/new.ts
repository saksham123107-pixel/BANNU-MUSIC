import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { escapeHtml } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { albumCard, pageHead } from "./helpers";
import type { RouteContext } from "../router";

const YEARS = [new Date().getFullYear(), new Date().getFullYear() - 1];

export async function newReleasesView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead("Fresh", "New releases", "Recent albums and singles across genres and languages, straight from the catalogues."),
  );

  const tabs = h("div", { class: "tabs", style: "margin-bottom:22px" });
  const body = h("div", {});
  root.append(tabs, body);

  const year = YEARS[0];
  const queries = [
    { label: "All", q: `new releases ${year}` },
    { label: "Hindi", q: `new hindi songs ${year}` },
    { label: "Punjabi", q: `new punjabi songs ${year}` },
    { label: "Tamil", q: `new tamil songs ${year}` },
    { label: "Telugu", q: `new telugu songs ${year}` },
    { label: "English", q: `new english songs ${year}` },
    { label: "Indie", q: `new indie ${year}` },
  ];

  let active = queries[0].label;

  const load = async (query: string) => {
    body.replaceChildren(skeletonRows(8));
    tabs.querySelectorAll<HTMLElement>(".tab").forEach((t) => t.classList.toggle("active", t.textContent === active));
    try {
      const res = await api.search(query, 40);
      body.replaceChildren();
      if (res.albums.length > 0) {
        const grid = h("div", { class: "grid album-cards", style: "margin-bottom:30px" });
        for (const album of res.albums) grid.append(albumCard(album, (a) => ctx.navigate("album", a.id)));
        body.append(h("section", { class: "shelf" }, h("div", { class: "shelf-head" }, h("h2", { text: "Albums" })), grid));
      }
      if (res.tracks.length > 0) {
        body.append(
          h("section", { class: "shelf" },
            h("div", { class: "shelf-head" }, h("h2", { text: "Singles & tracks" })),
            new TrackList(res.tracks, { context: res.tracks }).el,
          ),
        );
      }
      if (res.tracks.length === 0 && res.albums.length === 0) {
        body.append(
          emptyState(
            "Nothing new found",
            `The providers returned no ${YEARS[0]} releases for this filter. Try another tab.`,
          ),
        );
      }
      if (res.providersFailed.length) {
        body.prepend(
          h("div", {
            class: "small",
            style: "color:#fcd34d;margin-bottom:14px",
            text: `Partial results — ${res.providersFailed.map((f) => escapeHtml(f.provider)).join(", ")} did not respond.`,
          }),
        );
      }
    } catch (err) {
      body.replaceChildren(errorState("Could not load new releases", (err as Error).message, () => void load(query)));
    }
  };

  for (const q of queries) {
    const tab = h("button", { class: `tab ${q.label === active ? "active" : ""}`, text: q.label });
    tab.addEventListener("click", () => {
      active = q.label;
      void load(q.q);
    });
    tabs.append(tab);
  }

  await load(queries[0].q);
  return root;
}

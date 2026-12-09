import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { debounce } from "../lib/format";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { albumCard, artistCard, pageHead } from "./helpers";
import type { RouteContext, Navigate } from "../router";
import type { SearchResults } from "../lib/types";

export function searchView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  const head = pageHead("Global search", "Search everything", "One query, every provider, duplicates merged.");
  root.append(head);

  const status = h("div", { class: "row small muted", style: "margin-bottom:16px;gap:14px;flex-wrap:wrap" });
  const content = h("div", {});
  root.append(status, content);

  let list: TrackList | null = null;
  let latestQuery = "";

  const run = async (query: string) => {
    if (!query.trim()) {
      status.replaceChildren();
      content.replaceChildren(
        emptyState(
          "Start typing",
          "Search by song, artist or album. Results merge Audius (full songs), Deezer and iTunes (previews) and your local files.",
        ),
      );
      return;
    }
    latestQuery = query;
    content.replaceChildren(skeletonRows(8));
    status.replaceChildren();
    // A watchdog per query: a slow provider can never leave the user staring at
    // skeletons, but a newer keystroke always supersedes an older request.
    window.setTimeout(() => {
      if (latestQuery !== query || content.querySelector(".track-row")) return;
      if (!content.querySelector(".skeleton")) return;
      content.replaceChildren(
        errorState(
          "Search is taking too long",
          "The providers did not answer within 20 seconds. Check your connection and try again.",
          () => void run(query),
        ),
      );
    }, 20_000);
    try {
      const res = await api.search(query, 60);
      if (latestQuery !== query || !ctx.isCurrent()) return; // a newer query won
      renderResults(res);
    } catch (err) {
      if (latestQuery !== query || !ctx.isCurrent()) return;
      content.replaceChildren(errorState("Search failed", (err as Error).message, () => void run(query)));
    }
  };

  const renderResults = (res: SearchResults) => {
    list?.destroy();
    content.replaceChildren();

    const total = res.tracks.length + res.artists.length + res.albums.length;
    if (total === 0) {
      content.append(
        emptyState(
          `No results for “${res.query}”`,
          "Try a shorter query, a different spelling, or a language name. Nothing was hidden — the providers genuinely had no matches.",
        ),
      );
      return;
    }

    status.innerHTML = `
      <span>${res.tracks.length} songs</span>
      <span>${res.artists.length} artists</span>
      <span>${res.albums.length} albums</span>
      <span>${res.tookMs} ms</span>
      <span>${res.providersOk.map((p) => `<span class="tag" style="margin-right:4px">${escapeHtml(p)}</span>`).join("")}</span>
    `;
    if (res.providersFailed.length > 0) {
      const warn = h("div", {
        class: "row small",
        style:
          "gap:8px;padding:10px 14px;border-radius:12px;background:rgba(245,158,11,.1);border:1px solid rgba(245,158,11,.3);margin-bottom:16px;color:#fcd34d",
      });
      warn.textContent = `Some providers did not answer: ${res.providersFailed
        .map((f) => `${f.provider} (${f.message})`)
        .join("; ")}`;
      content.append(warn);
    }

    if (res.tracks.length > 0) {
      const section = h("section", { class: "shelf" });
      section.append(h("div", { class: "shelf-head" }, h("h2", { text: "Songs" })));
      list = new TrackList(res.tracks, { context: res.tracks });
      section.append(list.el);
      content.append(section);
    }

    if (res.artists.length > 0) {
      const section = h("section", { class: "shelf" });
      section.append(h("div", { class: "shelf-head" }, h("h2", { text: "Artists" })));
      const grid = h("div", { class: "grid cards" });
      for (const artist of res.artists) grid.append(artistCard(artist, (a) => ctx.navigate("artist", a.id)));
      section.append(grid);
      content.append(section);
    }

    if (res.albums.length > 0) {
      const section = h("section", { class: "shelf" });
      section.append(h("div", { class: "shelf-head" }, h("h2", { text: "Albums" })));
      const grid = h("div", { class: "grid album-cards" });
      for (const album of res.albums) grid.append(albumCard(album, (a) => ctx.navigate("album", a.id)));
      section.append(grid);
      content.append(section);
    }
  };

  const debounced = debounce((q: string) => void run(q), 320);

  // Seed from the URL parameter, or the topbar input if the user typed first.
  const initial = ctx.param ?? ctx.shell.searchInput.value;
  if (initial) {
    ctx.shell.searchInput.value = initial;
    void run(initial);
  } else {
    content.append(
      emptyState(
        "Start typing",
        "Search by song, artist or album. Results merge Audius (full songs), Deezer and iTunes (previews) and your local files.",
      ),
    );
  }

  ctx.shell.searchInput.oninput = () => debounced(ctx.shell.searchInput.value);

  return root;
}

export function navigateToSearch(navigate: Navigate, query: string): void {
  navigate("search", query);
}

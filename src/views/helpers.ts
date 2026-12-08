/** Shared building blocks for the screen modules. */
import { player } from "../core/player";
import { artworkEl, escapeHtml, h } from "../lib/dom";
import { artworkFallback, formatCount, initials } from "../lib/format";
import { icon } from "../lib/icons";
import type { Album, Artist, Shelf, Track } from "../lib/types";
import { audioTag, toast } from "../components/ui";

export function pageHead(eyebrow: string, title: string, body?: string): HTMLElement {
  const el = h("div", { class: "page-head" });
  el.innerHTML = `<div class="eyebrow">${escapeHtml(eyebrow)}</div><h1>${escapeHtml(title)}</h1>${
    body ? `<p>${escapeHtml(body)}</p>` : ""
  }`;
  return el;
}

export function shelfHead(title: string, sub?: string | null, action?: HTMLElement): HTMLElement {
  const el = h("div", { class: "shelf-head" });
  el.innerHTML = `<h2>${escapeHtml(title)}</h2>${sub ? `<span class="sub">${escapeHtml(sub)}</span>` : ""}`;
  if (action) {
    el.append(h("div", { class: "spacer" }), action);
  }
  return el;
}

/** A large artwork tile for a track; the primary unit of the home screen. */
export function trackCard(track: Track, context: Track[]): HTMLElement {
  const card = h("button", { class: "card", "aria-label": `Play ${track.title}` });
  const art = h("div", { class: "art" });
  art.append(
    artworkEl(
      track.artwork && !track.artwork.startsWith("localart:") ? track.artwork : null,
      `${track.title} artwork`,
      artworkFallback(track),
      initials(track.artist || track.title),
    ),
  );
  const fab = h("span", { class: "play-fab" });
  fab.innerHTML = icon("play", 20);
  art.append(fab);
  card.append(art);
  const title = h("div", { class: "title", text: track.title });
  const meta = h("div", { class: "meta", text: track.artist || "Unknown artist" });
  card.append(title, meta);
  if (track.audio === "preview") {
    const badge = h("span", { class: "tag preview", style: "position:absolute;top:18px;right:18px;backdrop-filter:blur(8px)", text: "30s" });
    card.append(badge);
  }
  card.addEventListener("click", () => {
    if (track.audio === "unavailable") {
      toast(track.reason ?? "This track is not streamable", "error");
      return;
    }
    void player.playTrack(track, context);
  });
  return card;
}

export function albumCard(album: Album, onOpen: (album: Album) => void): HTMLElement {
  const card = h("button", { class: "card", "aria-label": `Open ${album.title}` });
  const art = h("div", { class: "art" });
  art.append(
    artworkEl(album.artwork, `${album.title} artwork`, `linear-gradient(135deg,#4c1d95,#9d174d)`, initials(album.title)),
  );
  card.append(art);
  card.append(h("div", { class: "title", text: album.title }));
  card.append(
    h("div", {
      class: "meta",
      text: [album.artist, album.year ? String(album.year) : null].filter(Boolean).join(" · "),
    }),
  );
  card.addEventListener("click", () => onOpen(album));
  return card;
}

export function artistCard(artist: Artist, onOpen: (artist: Artist) => void): HTMLElement {
  const card = h("button", { class: "card", "aria-label": `Open ${artist.name}` });
  const art = h("div", { class: "art round" });
  art.append(
    artworkEl(artist.image, `${artist.name} photo`, `linear-gradient(135deg,#1e3a8a,#7e22ce)`, initials(artist.name)),
  );
  card.append(art);
  card.append(h("div", { class: "title", text: artist.name, style: "text-align:center" }));
  card.append(
    h("div", {
      class: "meta",
      text: artist.followers != null ? `${formatCount(artist.followers)} listeners` : "Artist",
      style: "text-align:center",
    }),
  );
  card.addEventListener("click", () => onOpen(artist));
  return card;
}

/** Render one aggregated shelf: cards for tracks, grids for albums/artists. */
export function renderShelf(shelf: Shelf, opts: { onAlbum?: (a: Album) => void; onArtist?: (a: Artist) => void; all?: () => void } = {}): HTMLElement {
  const wrap = h("section", { class: "shelf" });
  const more = opts.all
    ? Object.assign(h("button", { class: "more", text: "See all" }), {})
    : undefined;
  if (more && opts.all) more.addEventListener("click", opts.all);
  wrap.append(shelfHead(shelf.title, shelf.subtitle, more));

  if (shelf.tracks.length > 0) {
    const rail = h("div", { class: "rail" });
    for (const track of shelf.tracks.slice(0, 20)) {
      rail.append(trackCard(track, shelf.tracks));
    }
    wrap.append(rail);
  } else if (shelf.albums.length > 0 && opts.onAlbum) {
    const grid = h("div", { class: "grid album-cards" });
    for (const album of shelf.albums.slice(0, 12)) grid.append(albumCard(album, opts.onAlbum));
    wrap.append(grid);
  } else if (shelf.artists.length > 0 && opts.onArtist) {
    const grid = h("div", { class: "grid cards" });
    for (const artist of shelf.artists.slice(0, 12)) grid.append(artistCard(artist, opts.onArtist));
    wrap.append(grid);
  }
  return wrap;
}

/** Horizontal genre/language chips that load a genre feed. */
export const GENRES = [
  "Bollywood",
  "Punjabi",
  "Hindi",
  "Tamil",
  "Telugu",
  "Bengali",
  "Marathi",
  "Bhojpuri",
  "Indie",
  "Lo-Fi",
  "Hip-Hop",
  "EDM",
  "Rock",
  "Classical",
  "Instrumental",
  "Remixes",
];

export function genreChips(onPick: (genre: string) => void): HTMLElement {
  const wrap = h("div", { class: "tabs", style: "flex-wrap:wrap;border-radius:18px;margin-bottom:26px" });
  for (const g of GENRES) {
    const b = h("button", { class: "tab", text: g });
    b.addEventListener("click", () => onPick(g));
    wrap.append(b);
  }
  return wrap;
}

export function trackCountLabel(tracks: Track[]): string {
  const previews = tracks.filter((t) => t.audio === "preview").length;
  const full = tracks.filter((t) => t.audio === "full").length;
  const bits = [`${tracks.length} tracks`];
  if (full) bits.push(`${full} full`);
  if (previews) bits.push(`${previews} previews`);
  return bits.join(" · ");
}

export { audioTag };

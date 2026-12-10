/** Shared building blocks for the screen modules. */
import { player } from "../core/player";
import { artworkEl, escapeHtml, h } from "../lib/dom";
import { artworkFallback, formatCount, initials, isLiveStream } from "../lib/format";
import { icon } from "../lib/icons";
import type { Album, Artist, Shelf, Track } from "../lib/types";
import { audioTag, toast } from "../components/ui";

/**
 * Rails use a mask fade on the clipped edge; drop the fade once the user has
 * scrolled to the end so the last card is shown at full opacity.
 */
export function attachRailFade(rail: HTMLElement): HTMLElement {
  const sync = (): void => {
    const atEnd = rail.scrollLeft + rail.clientWidth >= rail.scrollWidth - 4;
    rail.classList.toggle("at-end", atEnd);
  };
  rail.addEventListener("scroll", sync, { passive: true });
  requestAnimationFrame(sync);
  return rail;
}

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
      // A radio station has no cover art: its own name is the identifying mark,
      // not the country (which collapsed every station to a single "I").
      initials(isLiveStream(track.provider) ? track.title : track.artist || track.title),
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
    const badge = h("span", { class: "tag preview", style: "position:absolute;top:18px;right:18px;text-transform:none", text: "30s" });
    card.append(badge);
  } else if (isLiveStream(track.provider)) {
    // Say what this actually is: an always-on stream, not a seekable track.
    const badge = h("span", { class: "tag live", title: "Live internet radio — cannot be seeked", text: "● LIVE" });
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
    artworkEl(album.artwork, `${album.title} artwork`, artworkFallback({ title: album.title, artist: album.artist }), initials(album.title)),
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
    artworkEl(artist.image, `${artist.name} photo`, artworkFallback({ title: artist.name, artist: "" }), initials(artist.name)),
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
    wrap.append(attachRailFade(rail));
  } else if (shelf.albums.length > 0 && opts.onAlbum) {
    const rail = h("div", { class: "rail" });
    for (const album of shelf.albums.slice(0, 12)) rail.append(albumCard(album, opts.onAlbum));
    wrap.append(attachRailFade(rail));
  } else if (shelf.artists.length > 0 && opts.onArtist) {
    const rail = h("div", { class: "rail" });
    for (const artist of shelf.artists.slice(0, 12)) rail.append(artistCard(artist, opts.onArtist));
    wrap.append(attachRailFade(rail));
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

/** Individual pills that wrap — previously these were tabs inside one outlined
 * slab, which read as a single broken control. */
export function genreChips(onPick: (genre: string) => void, active?: string): HTMLElement {
  const wrap = h("div", { class: "chips" });
  for (const g of GENRES) {
    const b = h("button", {
      class: `chip${active && active.toLowerCase() === g.toLowerCase() ? " active" : ""}`,
      text: g,
    });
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

/**
 * Run a background fetch with a hard watchdog, guaranteeing exactly one
 * terminal state.
 *
 * Every screen that loads from providers needs this. Without it a provider
 * stack that never answers leaves a spinner running forever, which is
 * indistinguishable from a broken app. Results that arrive after the deadline,
 * or after the user has navigated away, are discarded.
 */
export function runLoad<T>(opts: {
  /** Perform the actual request. Called again on retry. */
  fetch: () => Promise<T>;
  /** True while this screen is still the one on display. */
  isCurrent: () => boolean;
  onResult: (value: T) => void;
  onError: (message: string, retry: () => void) => void;
  /** Shown if nothing answers in time. */
  onTimeout: (retry: () => void) => void;
  timeoutMs?: number;
}): () => void {
  let settled = false;
  let timer = 0;

  const start = (): void => {
    settled = false;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      if (settled || !opts.isCurrent()) return;
      settled = true;
      opts.onTimeout(start);
    }, opts.timeoutMs ?? 20_000);

    opts.fetch().then(
      (value) => {
        if (settled || !opts.isCurrent()) return;
        settled = true;
        window.clearTimeout(timer);
        opts.onResult(value);
      },
      (err: unknown) => {
        if (settled || !opts.isCurrent()) return;
        settled = true;
        window.clearTimeout(timer);
        opts.onError(err instanceof Error ? err.message : String(err), start);
      },
    );
  };

  start();
  return () => window.clearTimeout(timer);
}

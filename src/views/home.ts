import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRail } from "../components/ui";
import { icon } from "../lib/icons";
import { artworkEl } from "../lib/dom";
import { artworkFallback, initials } from "../lib/format";
import { player } from "../core/player";
import { genreChips, pageHead, renderShelf, runLoad } from "./helpers";
import type { Navigate } from "../router";
import type { Track } from "../lib/types";
import type { RouteContext } from "../router";

/**
 * Home paints its greeting, genre pills and skeleton rails synchronously, then
 * fills the shelves in as they arrive.
 *
 * It used to await `api.home()` before returning, so the router could not paint
 * anything at all until the whole provider fan-out finished — the "blank screen
 * with a spinner" that made the app feel broken on a slow connection.
 */
export function homeView(ctx: RouteContext | Navigate): HTMLElement {
  const navigate: Navigate = typeof ctx === "function" ? ctx : ctx.navigate;
  const isCurrent = typeof ctx === "function" ? () => true : ctx.isCurrent;

  const root = h("div", {});

  // Greeting with the reference's small heart mark beside it. A heart, not an
  // emoji: it is drawn as an SVG so it inherits the type colour and cannot
  // render as a yellow blob on some Android keyboards/font stacks.
  const head = pageHead(
    "Good to see you",
    greeting(),
    "Everything below comes from connected providers and your own library — nothing here is a placeholder.",
  );
  const heart = h("span", { class: "greet-heart", "aria-hidden": "true" });
  heart.innerHTML = icon("heart", 22);
  head.querySelector("h1")?.append(heart);
  // Centred masthead, as in the reference.
  head.classList.add("home-head");
  root.append(head);
  root.append(genreChips((genre) => navigate("genre", genre)));

  const content = h("div", {});
  root.append(content);
  content.append(skeletonRail(6), skeletonRail(6));

  const load = (): void => {
    content.replaceChildren(skeletonRail(6), skeletonRail(6));
    runLoad<Awaited<ReturnType<typeof api.home>>>({
      fetch: () => api.home(),
      isCurrent,
      onResult: (shelves) => {
        content.replaceChildren();
        if (shelves.length === 0) {
          content.append(
            emptyState(
              "Your home is empty",
              "Play a track, like a song or add a folder of music to fill this page. Trends load from the providers automatically.",
            ),
          );
          return;
        }
        // Featured banner: the first track that can actually be played, taken
        // from the shelves we just loaded. Derived from real data — never a
        // hand-written promo with a dead button.
        const featured = shelves
          .flatMap((sh) => sh.tracks)
          .find((t) => t.audio !== "unavailable");
        if (featured) content.append(featureHero(featured));

        for (const shelf of shelves) {
          content.append(
            renderShelf(shelf, {
              onAlbum: (a) => navigate("album", a.id),
              onArtist: (a) => navigate("artist", a.id),
              all: () => navigate("trending"),
            }),
          );
        }
      },
      onError: (message, retry) => {
        content.replaceChildren(errorState("Could not load your home", message, retry));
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

/**
 * The banner at the top of Home: a large serif line, an italic subtitle and one
 * filled Play button, carrying the first playable track from the loaded
 * shelves. Everything in it is real — a promotion with a dead button would be
 * exactly the kind of fake the app is not allowed to show.
 */
function featureHero(track: Track): HTMLElement {
  const el = h("section", { class: "feature-hero", "aria-label": "Featured track" });
  const copy = h("div", { class: "fh-copy" });

  const kicker = h("div", { class: "fh-kicker", text: "Your soundtrack" });
  const title = h("h2", { text: track.title });
  const sub = h("em", {
    text: track.artist
      ? `${track.artist}${track.album ? ` · ${track.album}` : ""}`
      : "Ready to play",
  });
  const play = h("button", { class: "fh-play", "aria-label": `Play ${track.title}` });
  play.innerHTML = `${icon("play", 15)}<span>Play now</span>`;
  play.addEventListener("click", () => void player.playTrack(track, [track]));

  copy.append(kicker, title, sub, play);

  const art = h("div", { class: "fh-art" });
  art.append(
    artworkEl(
      track.artwork ?? null,
      `${track.title} artwork`,
      artworkFallback(track),
      initials(track.artist || track.title),
    ),
  );

  el.append(copy, art);
  return el;
}

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Late night listening";
  if (hour < 12) return "Good morning";
  if (hour < 17) return "Good afternoon";
  if (hour < 21) return "Good evening";
  return "Tonight's soundtrack";
}

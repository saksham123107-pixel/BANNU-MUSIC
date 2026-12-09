import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRail } from "../components/ui";
import { genreChips, pageHead, renderShelf, runLoad } from "./helpers";
import type { Navigate } from "../router";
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
  root.append(
    pageHead(
      "Good to see you",
      greeting(),
      "Everything below comes from connected providers and your own library — nothing here is a placeholder.",
    ),
  );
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

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Late night listening";
  if (hour < 12) return "Good morning";
  if (hour < 17) return "Good afternoon";
  if (hour < 21) return "Good evening";
  return "Tonight's soundtrack";
}

import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRows } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { genreChips, pageHead, runLoad, GENRES } from "./helpers";
import type { RouteContext } from "../router";

/** Paints the header + chips immediately; the list streams in behind them. */
export function genreView(ctx: RouteContext): HTMLElement {
  const genre = ctx.param ?? GENRES[0];
  const root = h("div", {});
  root.append(pageHead("Language & genre", genre, `Popular ${genre} tracks from the providers, refreshed live.`));

  const chips = genreChips((g) => ctx.navigate("genre", g), genre);
  const body = h("div", {});
  root.append(chips, body);
  body.append(skeletonRows(10));

  const load = (): void => {
    body.replaceChildren(skeletonRows(10));
    runLoad<Awaited<ReturnType<typeof api.byGenre>>>({
      fetch: () => api.byGenre(genre, 60),
      isCurrent: ctx.isCurrent,
      onResult: (tracks) => {
        body.replaceChildren();
        if (tracks.length === 0) {
          body.append(emptyState(`Nothing in ${genre}`, "No provider returned tracks for this genre right now."));
          return;
        }
        body.append(new TrackList(tracks, { context: tracks }).el);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load this genre", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Providers are not responding", "This genre feed timed out. Try again in a moment.", retry),
        ),
    });
  };

  void load();
  return root;
}

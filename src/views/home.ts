import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, skeletonRail } from "../components/ui";
import { genreChips, pageHead, renderShelf } from "./helpers";
import type { Navigate } from "../router";

export async function homeView(navigate: Navigate): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead(
      "Good to see you",
      greeting(),
      "Everything below comes from connected providers and your own library — nothing here is a placeholder.",
    ),
  );

  const chips = genreChips((genre) => navigate("genre", genre));
  root.append(chips);

  const content = h("div", {});
  root.append(content);
  content.append(skeletonRail(6));

  try {
    const shelves = await api.home();
    content.replaceChildren();
    if (shelves.length === 0) {
      content.append(
        emptyState(
          "Your home is empty",
          "Play a track, like a song or add a folder of music to fill this page. Trends load from the providers automatically.",
        ),
      );
      return root;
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
  } catch (err) {
    content.replaceChildren(
      errorState("Could not load your home", (err as Error).message, () => void homeView(navigate)),
    );
  }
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

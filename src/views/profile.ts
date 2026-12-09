import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { errorState, loadingState } from "../components/ui";
import { pageHead, runLoad } from "./helpers";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

/**
 * Profile. This app has no accounts and no sign-in — everything is local — so
 * this screen reports what is actually true: listening counts from your own
 * database. It does not invent a user identity.
 */
export function profileView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  root.append(
    pageHead(
      "You",
      "Profile",
      "BANNU MUSIC has no account and no sign-in. Everything below is computed from your own local database, and nothing leaves this device.",
    ),
  );
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Reading your library"));

  runLoad<{
    info: Awaited<ReturnType<typeof api.appInfo>>;
    liked: Awaited<ReturnType<typeof api.likedTracks>>;
    recent: Awaited<ReturnType<typeof api.recentlyPlayed>>;
    local: Awaited<ReturnType<typeof api.localTracks>>;
    playlists: Awaited<ReturnType<typeof api.playlists>>;
  }>({
    fetch: async () => {
      const [info, liked, recent, local, playlists] = await Promise.all([
        api.appInfo(),
        api.likedTracks(),
        api.recentlyPlayed(),
        api.localTracks(undefined, 500),
        api.playlists(),
      ]);
      return { info, liked, recent, local, playlists };
    },
    isCurrent: ctx.isCurrent,
    onResult: ({ info, liked, recent, local, playlists }) => {
      body.replaceChildren();

      const card = h("div", { class: "panel" });
      const head = h("div", { class: "profile-head" });
      const avatar = h("div", { class: "profile-avatar" });
      avatar.innerHTML = icon("music", 26);
      const who = h("div", {});
      who.innerHTML = `<div class="profile-name">Local listener</div>
        <div class="small muted">No account · data stored on this device</div>`;
      head.append(avatar, who);
      card.append(head);

      const stats = h("div", { class: "stat-grid" });
      const add = (label: string, value: string | number): void => {
        const s = h("div", { class: "stat" });
        s.innerHTML = `<div class="stat-value">${value}</div><div class="stat-label">${label}</div>`;
        stats.append(s);
      };
      add("Liked songs", liked.length);
      add("Recently played", recent.length);
      add("Local files", local.length);
      add("Playlists", playlists.length);
      add("Version", info.version);
      add("Platform", info.platform);
      card.append(stats);
      body.append(card);

      const note = h("p", { class: "small muted", style: "margin-top:16px;max-width:70ch" });
      note.textContent =
        "Your likes, history, playlists and indexed folders live in a SQLite database inside the application data folder. Removing the app removes that data — there is no server copy to delete.";
      body.append(note);
    },
    onError: (message, retry) => body.replaceChildren(errorState("Could not read your profile", message, retry)),
    onTimeout: (retry) =>
      body.replaceChildren(errorState("Profile is slow to answer", "The database did not respond.", retry)),
    timeoutMs: 12_000,
  });

  return root;
}

/**
 * JustMusic — frontend entry point.
 *
 * Boot order matters: the shell is mounted first so the player exists before any
 * screen tries to use it, then the router resolves the current hash. Nothing is
 * fetched here — each screen asks the Rust core for exactly what it needs.
 */
import "./styles/app.css";
import { Shell, initialiseGlobalShortcuts } from "./components/shell";
import { route, setShell, startRouter, navigate } from "./router";
import { player } from "./core/player";
import { toast } from "./components/ui";

// Dev-only: give the UI realistic fixtures when it runs outside Tauri (design
// work and screenshots). Dead code in production builds — it is imported only
// under import.meta.env.DEV and never shadows a real backend.
if (import.meta.env.DEV) {
  const { installDevBridge } = await import("./dev/mock");
  installDevBridge();
  // Dev-only handle for automated UI checks (screenshot rig, perf runs). The
  // playback CDNs are unreachable in CI sandboxes, so the scrub position has to
  // be settable to verify that lyric highlighting follows the playhead.
  (window as unknown as Record<string, unknown>).__bannu = { player };
}

const root = document.getElementById("app");
if (!root) throw new Error("missing #app mount point");

const shell = new Shell((r, p) => navigate(r, p));
shell.mount(root);
setShell(shell);
initialiseGlobalShortcuts();

// Hand over from the inline boot screen (see index.html). Two frames, so the
// fade starts after the shell has actually painted — removing it on the same
// frame would flash the empty canvas underneath.
const boot = document.getElementById("boot");
if (boot) {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    boot.classList.add("done");
    setTimeout(() => boot.remove(), 380);
  }));
}

// ── routes (lazy: only the active screen's module is fetched) ──────────────
route("home", "Home", () => import("./views/home").then((m) => (ctx) => m.homeView(ctx)));
route("explore", "Explore", () => import("./views/explore").then((m) => (ctx) => m.exploreView(ctx)));
route("search", "Search", () => import("./views/search").then((m) => (ctx) => m.searchView(ctx)));
route("trending", "Trending", () => import("./views/trending").then((m) => (ctx) => m.trendingView(ctx)));
route("new", "New releases", () => import("./views/new").then((m) => (ctx) => m.newReleasesView(ctx)));
route("artists", "Artists", () => import("./views/artists").then((m) => (ctx) => m.artistsView(ctx)));
route("artist", "Artist", () => import("./views/artists").then((m) => (ctx) => m.artistsView(ctx)));
route("albums", "Albums", () => import("./views/albums").then((m) => (ctx) => m.albumsView(ctx)));
route("album", "Album", () => import("./views/albums").then((m) => (ctx) => m.albumsView(ctx)));
route("playlists", "Playlists", () => import("./views/playlists").then((m) => (ctx) => m.playlistsView(ctx)));
route("playlist", "Playlist", () => import("./views/playlists").then((m) => (ctx) => m.playlistsView(ctx)));
route("liked", "Liked songs", () => import("./views/liked").then((m) => (ctx) => m.likedView(ctx)));
route("recent", "Recently played", () => import("./views/recent").then((m) => (ctx) => m.recentlyPlayedView(ctx)));
route("library", "Library", () => import("./views/library").then((m) => (ctx) => m.libraryView(ctx)));
route("local", "Local music", () => import("./views/local").then((m) => (ctx) => m.localView(ctx)));
route("downloads", "Downloads", () => import("./views/downloads").then((m) => (ctx) => m.downloadsView(ctx)));
route("settings", "Settings", () => import("./views/settings").then((m) => (ctx) => m.settingsView(ctx)));
route("about", "About", () => import("./views/about").then((m) => (ctx) => m.aboutView(ctx)));
route("lyrics", "Lyrics", () => import("./views/lyrics").then((m) => (ctx) => m.lyricsView(ctx)));
route("queue", "Queue", () => import("./views/queue").then((m) => (ctx) => m.queueView(ctx)));
route("player", "Player", () => import("./views/fullplayer").then((m) => (ctx) => m.fullPlayerView(ctx)));
route("genre", "Genre", () => import("./views/genre").then((m) => (ctx) => m.genreView(ctx)));
route("charts", "Charts", () => import("./views/charts").then((m) => (ctx) => m.chartsView(ctx)));
route("folders", "Folders", () => import("./views/folders").then((m) => (ctx) => m.foldersView(ctx)));
route("profile", "Profile", () => import("./views/profile").then((m) => (ctx) => m.profileView(ctx)));

startRouter();

// ── native integration ─────────────────────────────────────────────────────
// Media keys, the Windows now-playing panel and Android lock-screen controls
// are driven from the player through the Media Session API (see player.ts).

// Resume the previous queue, paused at its last position.
void player.resumeLastSession();

// Android: hardware Back closes an overlay before leaving the screen.
document.addEventListener("keydown", (ev) => {
  if (ev.key === "Escape") {
    const full = document.querySelector(".fullplayer.open");
    const queue = document.querySelector(".queue-panel.open");
    if (full) shell.closeFullPlayer();
    else if (queue) queue.classList.remove("open");
  }
});

window.addEventListener("error", (ev) => {
  if (ev.message?.includes("ResizeObserver")) return;
  toast(`Unexpected error: ${ev.message}`, "error");
});

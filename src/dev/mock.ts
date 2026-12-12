/**
 * DEV-ONLY UI fixture bridge.
 *
 * The real app talks to Rust over Tauri IPC. When the frontend is opened in a
 * plain browser (design work, screenshots, visual regression), there is no
 * backend at all — every screen would show a connection error and the layout
 * could not be judged.
 *
 * This module supplies realistic fixtures so the interface can be inspected.
 * It is:
 *   - imported only under `import.meta.env.DEV`, so `vite build` removes it;
 *   - activated only when the Tauri IPC bridge is absent;
 *   - never a source of truth for the shipped app (no fake data in production).
 */
import { invoke } from "@tauri-apps/api/core";
import type { Album, Playlist, Shelf, Track } from "../lib/types";

const t = (
  id: string,
  title: string,
  artist: string,
  album: string,
  audio: "full" | "preview" = "full",
  durationMs = 214_000,
  genre = "Bollywood",
): Track => ({
  id,
  provider: id.split(":")[0],
  providerId: id.split(":")[1],
  title,
  artist,
  album,
  durationMs,
  artwork: null,
  genre,
  year: 2024,
  audio,
  explicit: false,
});

const TRACKS: Track[] = [
  t("audius:a1", "Kesariya", "Arijit Singh", "Brahmastra", "full", 268_000),
  t("audius:d2", "Tum Hi Ho", "Arijit Singh", "Aashiqui 2", "full", 262_000),
  t("audius:a3", "Apna Bana Le", "Arijit Singh", "Bhediya", "full", 261_000),
  t("audius:d4", "Chaleya", "Anirudh Ravichander", "Jawan", "full", 195_000),
  t("audius:a5", "Raata Lambiyan", "Asees Kaur", "Shershaah", "full", 300_000),
  t("audius:i6", "Tere Hawaale", "Arijit Singh", "Laal Singh Chaddha", "full", 320_000),
  t("audius:a7", "Gehra Hua", "Pritam", "Brahmastra", "full", 254_000),
  t("audius:d8", "Kala Chashma", "Badshah", "Baar Baar Dekho", "full", 187_000),
  t("audius:a9", "Naatu Naatu", "M. M. Keeravani", "RRR", "full", 216_000),
  t("audius:i10", "Bhool Bhulaiyaa 3", "Pitbull", "Bhool Bhulaiyaa 3", "full", 205_000),
  t("audius:a11", "Lutt Le Gaya", "Arijit Singh", "Animal", "full", 241_000),
  t("audius:d12", "Zinda Banda", "Anirudh Ravichander", "Jawan", "full", 258_000),
];

/** Openly licensed and live sources, so the new shelves can be seen in dev. */
const FREE_TRACKS: Track[] = [
  t("openverse:ov1", "Bollywood Hills - Female Mix", "Hasenchat", "Bollywood Hills", "full", 317_000),
  t("openverse:ov2", "Bollywood - Chillout Mix", "Hasenchat", "Bollywood Hills", "full", 347_000),
  t("archive:ar1", "Dark Halloween", "Stanislav Barantsov", "Dark Halloween", "full", 54_000),
  t("openverse:ov3", "Monsoon Ragas", "Tansen Project", "Monsoon", "full", 284_000),
  t("archive:ar2", "Midnight Raga", "Various", "Raga Transfers", "full", 192_000),
];

const RADIO_TRACKS: Track[] = [
  t("radio:r1", "Hindi Gold Radio", "India", "bollywood · hindi · oldies", "full", 0),
  t("radio:r2", "Fnf.Fm Hindi", "India", "bollywood", "full", 0),
  t("radio:r3", "Radio Mirchi", "India", "hindi · hits", "full", 0),
  t("radio:r4", "Punjabi Radio", "India", "punjabi · bhangra", "full", 0),
];

const shelf = (title: string, subtitle: string | null, tracks: Track[]): Shelf => ({
  title,
  subtitle,
  tracks,
  albums: [],
  artists: [],
});

const ALBUM_LIST: Album[] = [
  { id: "audius:al1", provider: "audius", title: "Brahmastra", artist: "Pritam", year: 2022, artwork: null, trackCount: 10 },
  { id: "audius:al2", provider: "audius", title: "Animal", artist: "Various", year: 2023, artwork: null, trackCount: 14 },
  { id: "audius:al3", provider: "audius", title: "Aashiqui 2", artist: "Jeet Gannguli", year: 2013, artwork: null, trackCount: 12 },
  { id: "audius:al4", provider: "audius", title: "Jawan", artist: "Anirudh", year: 2023, artwork: null, trackCount: 9 },
  { id: "audius:al5", provider: "audius", title: "Shershaah", artist: "Various", year: 2021, artwork: null, trackCount: 11 },
  { id: "audius:al6", provider: "audius", title: "RRR", artist: "M. M. Keeravani", year: 2022, artwork: null, trackCount: 8 },
];

const ARTISTS = ["Arijit Singh", "Anirudh Ravichander", "Pritam", "Shreya Ghoshal", "Badshah", "A. R. Rahman"].map(
  (name, i) => ({
    id: `audius:ar${i}`,
    provider: "audius",
    name,
    image: null,
    followers: 1_200_000 - i * 130_000,
    genres: [],
  }),
);

const PLAYLISTS: Playlist[] = [
  { id: "pl:1", name: "Late night drive", description: null, artwork: null, trackCount: 24, provider: "local", createdAt: 1, updatedAt: 1 },
  { id: "pl:2", name: "Bollywood 2024", description: null, artwork: null, trackCount: 41, provider: "local", createdAt: 1, updatedAt: 1 },
  { id: "pl:3", name: "Focus / lo-fi", description: null, artwork: null, trackCount: 18, provider: "local", createdAt: 1, updatedAt: 1 },
];

const homeShelves = (): Shelf[] => [
  shelf("Jump back in", "Recently played", TRACKS.slice(0, 8)),
  shelf("Liked songs", "12 tracks", TRACKS.slice(2, 10)),
  shelf("Trending now", "From Audius", TRACKS),
  shelf("Free & openly licensed", "Internet Archive · full-length, Creative Commons", FREE_TRACKS.slice(0, 3)),
  shelf("Independent & CC-licensed", "Openverse · complete songs, artist-credited", FREE_TRACKS.slice(0, 2).concat(FREE_TRACKS.slice(3))),
  shelf("Live radio", "Radio Browser · always-on streams", RADIO_TRACKS),
  shelf("Bollywood", "Popular right now", TRACKS.slice(4, 12)),
  shelf("Punjabi", "Popular right now", TRACKS.slice(1, 9)),
  shelf("On this device", "37 files", TRACKS.slice(0, 6).map((x) => ({ ...x, audio: "full" as const, provider: "local" }))),
];

const handlers: Record<string, (args: any) => unknown> = {
  home: () => homeShelves(),
  explore: () => [
    shelf("Openly licensed", "Internet Archive · free to play in full", FREE_TRACKS),
    shelf("Live radio", "Radio Browser · always-on streams", RADIO_TRACKS),
    shelf("Charts", "What people are playing", TRACKS),
    shelf("Hindi hits", null, TRACKS.slice(1, 9)),
    shelf("Tamil hits", null, TRACKS.slice(3, 11)),
  ],
  trending: () => TRACKS,
  by_genre: () => TRACKS,
  search: (a) => ({
    query: a.query,
    tracks: TRACKS,
    artists: ARTISTS.slice(0, 4),
    albums: ALBUM_LIST.slice(0, 4),
    playlists: PLAYLISTS.slice(0, 2),
    providersOk: ["audius", "archive", "openverse"],
    providersFailed: [],
    tookMs: 412,
  }),
  liked_tracks: () => TRACKS.slice(0, 9),
  set_like: () => true,
  recently_played: () => TRACKS.slice(2, 11),
  record_play: () => null,
  playlists: () => PLAYLISTS,
  playlist_tracks: () => TRACKS.slice(0, 7),
  create_playlist: (a) => ({
    id: "pl:new",
    name: a.name,
    trackCount: 0,
    provider: "local",
    description: null,
    artwork: null,
    createdAt: 1,
    updatedAt: 1,
  }),
  album_tracks: () => [ALBUM_LIST[0], TRACKS.slice(0, 8)],
  artist_tracks: () => TRACKS,
  local_tracks: () => TRACKS.slice(0, 10).map((x) => ({ ...x, provider: "local", audio: "full" as const })),
  local_folders: () => ["C:\\Users\\you\\Music", "D:\\Bollywood"],
  downloads: () => ({
    entries: [
      { trackId: "audius:d2", file: "audius_d2", bytes: 720_000, cachedAt: Date.now() - 86_400_000, track: TRACKS[1] },
      { trackId: "audius:i6", file: "audius_i6", bytes: 810_000, cachedAt: Date.now() - 172_800_000, track: TRACKS[5] },
    ],
    totalBytes: 1_530_000,
  }),
  providers: () => [
    { id: "audius", name: "Audius", enabled: true, capability: "full", note: "Open Audio Protocol — full songs.", healthy: true },
    { id: "archive", name: "Internet Archive", enabled: true, capability: "full", note: "Public-domain and Creative-Commons audio, full-length.", healthy: true },
    { id: "openverse", name: "Openverse", enabled: true, capability: "full", note: "Openly licensed music from Jamendo and others.", healthy: true },
    { id: "radio", name: "Radio Browser", enabled: true, capability: "full", note: "~50,000 live internet radio stations.", healthy: true },
    { id: "web", name: "Web (yt-dlp)", enabled: true, capability: "full", note: "Full-length audio resolved by yt-dlp.", healthy: true },
    { id: "local", name: "Local files", enabled: true, capability: "local", note: "Your own files.", healthy: true },
  ],
  provider_health: () => [],
  app_info: () => ({
    version: "1.0.1",
    dbPath: "C:\\Users\\you\\AppData\\Roaming\\music.bannu.app\\bannu-music.db",
    cacheDir: "C:\\Users\\you\\AppData\\Local\\music.bannu.app",
    localFiles: 37,
    likes: 12,
    playlists: 3,
    platform: "windows",
  }),
  get_setting: () => null,
  set_setting: () => null,
  // Mirrors the real LRCLIB shape so the synced-lyrics pane can be developed in
  // the browser. The lines are timings only; the words are placeholders.
  lyrics: () => ({
    text: null,
    source: "LRCLIB",
    note: null,
    sourceUrl: null,
    synced: [
      { timeMs: 0, text: "Demo lyrics line one" },
      { timeMs: 6000, text: "Second line, timed to the music" },
      { timeMs: 12000, text: "Third line highlights in copper" },
      { timeMs: 18000, text: "Fourth line keeps the rhythm" },
      { timeMs: 24000, text: "Fifth line scrolls into view" },
      { timeMs: 30000, text: "Playback continues past the lyrics" },
    ],
  }),
  resolve_track: () => ({ url: "https://example.invalid/a.mp3", kind: "full", title: "", artist: "" }),
  // Mirrors the real command's shape. The dev bridge has no Rust proxy, so it
  // returns a plain URL the element tries (and fails on, as in the sandbox)
  // rather than inventing a working stream.
  resolve_stream_url: () => ({
    url: "https://example.invalid/a.mp3",
    kind: "full",
    title: "",
    artist: "",
  }),
  media_update: () => null,
  supported_audio_extensions: () => ["mp3", "flac"],
};

export function installDevBridge(): void {
  const w = window as unknown as Record<string, unknown>;
  const hasTauri = Boolean("__TAURI_INTERNALS__" in w || "__TAURI__" in w);
  if (hasTauri) return; // real backend present: never shadow it
  (w as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args?: Record<string, unknown>) => {
      const handler = handlers[cmd];
      if (!handler) {
        throw new Error(`[dev bridge] no fixture for command "${cmd}"`);
      }
      // Small delay so loading skeletons are exercised like the real thing.
      await new Promise((r) => setTimeout(r, 180));
      return handler(args ?? {});
    },
    convertFileSrc: (p: string) => p,
    transformCallback: (cb: unknown) => cb,
  };
  // Keep the imported symbol referenced so tree-shaking keeps the module shape.
  void invoke;
}

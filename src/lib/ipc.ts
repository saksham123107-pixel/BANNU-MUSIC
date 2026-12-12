/**
 * The single boundary to the Rust core.
 *
 * Everything the UI knows about music comes through here. There are no mock
 * responses and no sample data: if a command fails, the error surfaces.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  Album,
  AppInfo,
  CacheSummary,
  LyricsResult,
  Playlist,
  ProviderStatus,
  ResolvedTrack,
  ScanReport,
  SearchResults,
  Shelf,
  Track,
} from "./types";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    // Tauri rejects with the string the Rust side returned.
    throw new Error(typeof err === "string" ? err : String(err));
  }
}

export const api = {
  search: (query: string, limit = 50) => call<SearchResults>("search", { query, limit }),
  trending: (limit = 40) => call<Track[]>("trending", { limit }),
  byGenre: (genre: string, limit = 30) => call<Track[]>("by_genre", { genre, limit }),
  artistTracks: (artistId: string) => call<Track[]>("artist_tracks", { artistId }),
  albumTracks: (albumId: string) => call<[Album, Track[]]>("album_tracks", { albumId }),
  home: () => call<Shelf[]>("home"),
  explore: () => call<Shelf[]>("explore"),

  resolveTrack: (track: Track) => call<ResolvedTrack>("resolve_track", { track }),
  resolveStreamUrl: (track: Track) => call<ResolvedTrack>("resolve_stream_url", { track }),

  likedTracks: () => call<Track[]>("liked_tracks"),
  setLike: (track: Track, liked: boolean) => call<boolean>("set_like", { track, liked }),
  recentlyPlayed: () => call<Track[]>("recently_played"),
  recordPlay: (track: Track, msPlayed: number) => call<void>("record_play", { track, msPlayed }),

  playlists: () => call<Playlist[]>("playlists"),
  createPlaylist: (name: string) => call<Playlist>("create_playlist", { name }),
  renamePlaylist: (id: string, name: string) => call<void>("rename_playlist", { id, name }),
  deletePlaylist: (id: string) => call<void>("delete_playlist", { id }),
  playlistTracks: (id: string) => call<Track[]>("playlist_tracks", { id }),
  addToPlaylist: (playlistId: string, track: Track) =>
    call<void>("add_to_playlist", { playlistId, track }),
  removeFromPlaylist: (playlistId: string, trackId: string) =>
    call<void>("remove_from_playlist", { playlistId, trackId }),

  scanFolder: (path: string) => call<ScanReport>("scan_folder", { path }),
  localFolders: () => call<string[]>("local_folders"),
  removeLocalFolder: (path: string) => call<void>("remove_local_folder", { path }),
  localTracks: (query?: string, limit = 500) => call<Track[]>("local_tracks", { query, limit }),
  localArtwork: (trackId: string) => call<string | null>("local_artwork", { trackId }),

  downloadTrack: (track: Track) => call<string>("download_track", { track }),
  downloads: () => call<CacheSummary>("downloads"),
  removeDownload: (trackId: string) => call<void>("remove_download", { trackId }),
  clearDownloads: () => call<number>("clear_downloads"),
  cachedTrackUrl: (trackId: string) => call<string>("cached_track_url", { trackId }),
  lyrics: (track: Track) => call<LyricsResult>("lyrics", { track }),

  providers: () => call<ProviderStatus[]>("providers"),
  providerHealth: () => call<ProviderStatus[]>("provider_health"),
  getSetting: (key: string) => call<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) => call<void>("set_setting", { key, value }),
  appInfo: () => call<AppInfo>("app_info"),
  clearHistory: () => call<void>("clear_history"),
};

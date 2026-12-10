/** Shared types — mirror of the Rust `models` module. */

export type AudioKind = "full" | "preview" | "unavailable";

export interface Track {
  id: string;
  provider: string;
  providerId: string;
  title: string;
  artist: string;
  artistId?: string | null;
  album: string;
  albumId?: string | null;
  durationMs: number;
  artwork?: string | null;
  genre?: string | null;
  year?: number | null;
  audio: AudioKind;
  streamUrl?: string | null;
  isrc?: string | null;
  explicit: boolean;
  localPath?: string | null;
  reason?: string | null;
}

export interface Artist {
  id: string;
  provider: string;
  name: string;
  image?: string | null;
  followers?: number | null;
  genres: string[];
}

export interface Album {
  id: string;
  provider: string;
  title: string;
  artist: string;
  year?: number | null;
  artwork?: string | null;
  trackCount?: number | null;
}

export interface Playlist {
  id: string;
  name: string;
  description?: string | null;
  artwork?: string | null;
  trackCount: number;
  provider: string;
  createdAt?: number | null;
  updatedAt?: number | null;
}

export interface Shelf {
  title: string;
  subtitle?: string | null;
  tracks: Track[];
  albums: Album[];
  artists: Artist[];
}

export interface ProviderFailure {
  provider: string;
  message: string;
}

export interface SearchResults {
  query: string;
  tracks: Track[];
  artists: Artist[];
  albums: Album[];
  playlists: Playlist[];
  providersOk: string[];
  providersFailed: ProviderFailure[];
  tookMs: number;
}

export interface ProviderStatus {
  id: string;
  name: string;
  enabled: boolean;
  capability: "full" | "preview" | "metadata" | "local";
  note: string;
  healthy?: boolean | null;
}

export interface ResolvedTrack {
  url: string;
  kind: AudioKind;
  title: string;
  artist: string;
}

export interface ScanReport {
  filesFound: number;
  added: number;
  updated: number;
  removed: number;
  folders: string[];
  tookMs: number;
}

export interface AppInfo {
  version: string;
  dbPath: string;
  cacheDir: string;
  localFiles: number;
  likes: number;
  playlists: number;
  platform: string;
}

export type RepeatMode = "off" | "all" | "one";

export interface CacheEntry {
  trackId: string;
  file: string;
  bytes: number;
  cachedAt: number;
  track?: Track | null;
}

export interface CacheSummary {
  entries: CacheEntry[];
  totalBytes: number;
}

/** One time-synced lyric line from LRCLIB. */
export interface LyricLine {
  timeMs: number;
  text: string;
}

export interface LyricsResult {
  text?: string | null;
  source: string;
  note?: string | null;
  /** Timed lines when the provider has them; empty for plain lyrics. */
  synced?: LyricLine[];
  sourceUrl?: string | null;
}

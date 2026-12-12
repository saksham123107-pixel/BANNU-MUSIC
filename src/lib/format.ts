import { convertFileSrc } from "@tauri-apps/api/core";
import type { AudioKind, Track } from "./types";

export function formatTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "0:00";
  const total = Math.floor(ms / 1000);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export function formatCount(n?: number | null): string {
  if (n == null) return "";
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

export function capabilityLabel(kind: AudioKind | string | null | undefined): string {
  switch (kind) {
    case "full":
      return "Full song";
    case "preview":
      return "30s preview";
    case "local":
      return "On this device";
    case "metadata":
      return "Metadata only";
    default:
      return "";
  }
}

/** True for sources that are a continuous stream: no seek, no duration. */
export function isLiveStream(provider: string): boolean {
  return provider === "radio";
}

export function providerLabel(provider: string): string {
  switch (provider) {
    case "audius":
      return "Audius";
    case "deezer":
      return "Deezer";
    case "itunes":
      return "iTunes";
    case "web":
      return "Web";
    case "archive":
      return "Internet Archive";
    case "openverse":
      return "Openverse";
    case "radio":
      return "Radio";
    case "local":
      return "Local";
    default:
      return provider;
  }
}

/**
 * Placeholder gradient when a provider has no artwork. Seeded from the whole
 * title+artist string (a single first letter collided constantly and produced
 * rows of identical blue tiles), and kept dark enough for white text on top.
 */
/* Warm, earthy gradients — copper, bronze, deep teal, terracotta. Deliberately
   not the default "purple tech" set: every tile should look like it belongs in a
   room with wood and warm light. Seeded from title+artist so a fallback is stable
   per track but varied across a row. */
const PALETTES: ReadonlyArray<readonly [string, string]> = [
  ["#8a5228", "#3c2a1c"], // copper → dark bronze
  ["#955c2d", "#4c3121"],
  ["#25484f", "#16292c"], // deep teal → charcoal
  ["#a5652f", "#5b3322"],
  ["#3d5a52", "#1f2b28"], // moss → charcoal
  ["#7d4a28", "#2e2620"],
  ["#2f5a61", "#1a2f33"], // teal → night
  ["#b07a4a", "#5e4130"], // sand → walnut
  ["#6b4a35", "#241d18"],
  ["#4c4530", "#1e1c16"], // olive → charcoal
];

export function artworkFallback(track: Pick<Track, "title" | "artist">): string {
  const seed = `${track.artist ?? ""}${track.title ?? ""}`;
  let hash = 0;
  for (let i = 0; i < seed.length; i++) hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
  const [a, b] = PALETTES[hash % PALETTES.length];
  return `linear-gradient(140deg, ${a}, ${b})`;
}

export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");
}

export function debounce<A extends unknown[]>(fn: (...args: A) => void, ms: number): (...args: A) => void {
  let t: ReturnType<typeof setTimeout> | undefined;
  return (...args: A) => {
    if (t) clearTimeout(t);
    t = setTimeout(() => fn(...args), ms);
  };
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatDate(ms: number): string {
  if (!ms) return "";
  return new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

/**
 * Turn a resolution result into something the media element can load.
 *
 * Three shapes arrive here:
 *   * `file://<path>` — a local file. Tauri's helper maps it onto the scoped
 *     asset origin for the platform.
 *   * `stream/<id>` — a provider stream, registered in Rust and served back
 *     same-origin by the streaming proxy. Routed through the same helper with
 *     the `justmusic` scheme so Windows/Android get `http://justmusic.localhost`
 *     and other platforms get `justmusic://localhost`.
 *   * a plain `http(s)://` URL — used as-is (this is the dev mock and any
 *     provider whose CDN does allow direct playback).
 */
export function toPlayableUrl(url: string): string {
  if (url.startsWith("file://")) return convertFileSrc(url.slice("file://".length));
  // `resolve_stream_url` already returns an absolute, platform-correct URL built
  // by Tauri's own converter in Rust. Re-deriving it here is what produced a
  // URL the media element rejected; pass it through untouched.
  return url;
}

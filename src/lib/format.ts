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

export function providerLabel(provider: string): string {
  switch (provider) {
    case "audius":
      return "Audius";
    case "deezer":
      return "Deezer";
    case "itunes":
      return "iTunes";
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
const PALETTES: ReadonlyArray<readonly [string, string]> = [
  ["#4c1d95", "#831843"],
  ["#1e3a8a", "#4c1d95"],
  ["#7c2d12", "#831843"],
  ["#134e4a", "#1e3a8a"],
  ["#3b0764", "#9d174d"],
  ["#164e63", "#5b21b6"],
  ["#422006", "#7c2d12"],
  ["#1e1b4b", "#0f766e"],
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
 * Local files come back from Rust as `file://<absolute path>`; Tauri's own
 * helper converts that to the correct asset origin for the platform. Provider
 * HTTPS URLs pass through unchanged.
 */
export function toPlayableUrl(url: string): string {
  if (!url.startsWith("file://")) return url;
  return convertFileSrc(url.slice("file://".length));
}

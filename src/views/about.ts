import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { pageHead } from "./helpers";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

export async function aboutView(ctx: RouteContext): Promise<HTMLElement> {
  const info = await api.appInfo().catch(() => null);
  const root = h("div", {});
  root.append(pageHead("About", "BANNU MUSIC", "A premium cross-platform player built with Rust, Tauri 2 and TypeScript."));

  const card = h("section", { class: "panel", style: "max-width:820px" });
  card.innerHTML = `
    <div class="row" style="gap:16px;align-items:center;margin-bottom:18px">
      <div class="brand-mark" style="width:56px;height:56px;border-radius:16px">${icon("music", 28)}</div>
      <div>
        <div style="font-size:20px;font-weight:800;letter-spacing:-.02em">BANNU MUSIC</div>
        <div class="small muted">Version ${escapeHtml(info?.version ?? "1.0.0")} · ${escapeHtml(info?.platform ?? "unknown platform")}</div>
      </div>
    </div>
    <p class="small muted" style="line-height:1.75;margin:0 0 16px">
      Built as one shared codebase for Windows and Android. The Rust core owns providers, search aggregation,
      metadata normalisation, the SQLite library, caching and playback coordination. The interface is HTML/CSS/TypeScript
      rendered inside the app's own window — no browser, no local server.
    </p>
    <div class="grid" style="gap:10px">
      ${row("Music sources", "Audius (full songs) · Deezer (30s previews) · iTunes (30s previews) · your local files")}
      ${row("Playback", "Full streams where licensed, clearly-labelled previews otherwise, never a fake button")}
      ${row("Library", "SQLite, stored locally with full-text search for your own files")}
      ${row("Privacy", "No accounts, no telemetry, no analytics")}
      ${row("Licensing", "Streams only what each provider authorises. No DRM circumvention, no redistribution")}
    </div>`;

  const credits = h("p", { class: "small muted", style: "margin-top:18px;line-height:1.7" });
  credits.innerHTML =
    "Metadata and previews come from the public Deezer and iTunes APIs and are used under their terms. " +
    "Full-length audio streams from Audius, where artists publish their own work. " +
    "Local playback uses files you already own. Credits for each provider are listed in Settings.";
  card.append(credits);

  root.append(card);
  void ctx;
  return root;
}

function row(label: string, value: string): string {
  return `<div style="display:flex;gap:16px;padding:10px 0;border-top:1px solid var(--stroke)">
    <div class="small" style="font-weight:650;min-width:118px">${escapeHtml(label)}</div>
    <div class="small muted" style="line-height:1.6">${escapeHtml(value)}</div>
  </div>`;
}

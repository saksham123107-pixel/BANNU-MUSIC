import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { loadingState, toast } from "../components/ui";
import { pageHead } from "./helpers";
import { player } from "../core/player";
import { icon } from "../lib/icons";
import { capabilityLabel } from "../lib/format";
import type { RouteContext } from "../router";
import type { ProviderStatus } from "../lib/types";

export async function settingsView(ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(pageHead("Preferences", "Settings", "Providers, playback behaviour, storage and privacy."));
  const body = h("div", { class: "grid", style: "gap:18px;max-width:820px" });
  root.append(body);
  body.append(loadingState("Loading settings"));

  const [providers, info, audiusKey] = await Promise.all([
    api.providers().catch(() => [] as ProviderStatus[]),
    api.appInfo().catch(() => null),
    api.getSetting("audius_api_key").catch(() => null),
  ]);
  body.replaceChildren();

  // ── providers ────────────────────────────────────────────────────────
  const provCard = h("section", { class: "panel" });
  provCard.append(h("div", { class: "section-title" }, h("h2", { text: "Music providers" })));
  provCard.append(
    h("p", {
      class: "small muted",
      style: "margin:-6px 0 16px",
      text: "Each provider is a real integration with its own licence terms. Availability is shown exactly as it is.",
    }),
  );

  const providerList = h("div", { class: "grid", style: "gap:10px" });
  for (const p of providers) {
    const row = h("div", { class: "row", style: "padding:12px 14px;border-radius:12px;background:rgba(255,255,255,.03);border:1px solid var(--stroke);align-items:flex-start" });
    const left = h("div", { style: "flex:1;min-width:0" });
    left.innerHTML = `<div style="display:flex;align-items:center;gap:8px;font-weight:650">${escapeHtml(p.name)}
      <span class="tag ${p.capability === "full" ? "full" : p.capability === "preview" ? "preview" : "local"}">${capabilityLabel(p.capability)}</span></div>
      <div class="small muted" style="margin-top:4px;line-height:1.5">${escapeHtml(p.note)}</div>`;
    const statusBadge = h("span", { class: "tag", text: p.healthy == null ? "check" : p.healthy ? "online" : "offline" });
    statusBadge.style.cursor = "pointer";
    statusBadge.title = "Click to test the connection";
    statusBadge.addEventListener("click", () => {
      statusBadge.textContent = "…";
      void api
        .providerHealth()
        .then((list) => {
          const found = list.find((x) => x.id === p.id);
          statusBadge.textContent = found?.healthy ? "online" : "offline";
          statusBadge.style.color = found?.healthy ? "#6ee7b7" : "#fca5a5";
        })
        .catch(() => {
          statusBadge.textContent = "offline";
          statusBadge.style.color = "#fca5a5";
        });
    });
    row.append(left, statusBadge);
    providerList.append(row);
  }
  provCard.append(providerList);

  // Audius key (optional, raises rate limits)
  const keyWrap = h("div", { style: "margin-top:18px" });
  keyWrap.innerHTML = `<div class="small" style="font-weight:650;margin-bottom:6px">Audius API key <span class="muted">(optional)</span></div>
    <div class="small muted" style="margin-bottom:8px">Without a key Audius works anonymously at a lower rate limit. A free key from audius.co/settings raises it. Stored locally in your database — never in the source or the UI bundle.</div>`;
  const keyRow = h("div", { class: "row", style: "gap:8px" });
  const keyInput = h("input", { class: "input", type: "password", placeholder: audiusKey ? "•••••••• (saved)" : "Paste key", value: "" });
  const saveKey = h("button", { class: "btn", text: "Save" });
  saveKey.addEventListener("click", () => {
    const value = keyInput.value.trim();
    if (!value) {
      toast("Paste a key first", "error");
      return;
    }
    void api
      .setSetting("audius_api_key", value)
      .then(() => {
        keyInput.value = "";
        keyInput.placeholder = "•••••••• (saved)";
        toast("Audius key saved", "success");
      })
      .catch((e: Error) => toast(e.message, "error"));
  });
  const clearKey = h("button", { class: "btn", text: "Remove" });
  clearKey.addEventListener("click", () => {
    void api
      .setSetting("audius_api_key", "")
      .then(() => {
        keyInput.placeholder = "Paste key";
        toast("Key removed — back to anonymous access");
      })
      .catch((e: Error) => toast(e.message, "error"));
  });
  keyRow.append(keyInput, saveKey, clearKey);
  keyWrap.append(keyRow);
  provCard.append(keyWrap);

  // ── playback ─────────────────────────────────────────────────────────
  const playCard = h("section", { class: "panel" });
  playCard.append(h("div", { class: "section-title" }, h("h2", { text: "Playback" })));
  const audioQuality = h("div", { class: "row", style: "justify-content:space-between;gap:14px;padding:10px 0" });
  audioQuality.innerHTML = `<div><div style="font-weight:600">Streaming quality</div>
    <div class="small muted">Audius serves MP3 at its native bitrate; previews are 128 kbps AAC/MP3 from the providers.</div></div>`;
  const qualityTag = h("span", { class: "tag", text: "Provider default" });
  audioQuality.append(qualityTag);
  playCard.append(audioQuality);

  const crossfade = h("div", { class: "row", style: "justify-content:space-between;gap:14px;padding:10px 0;border-top:1px solid var(--stroke)" });
  crossfade.innerHTML = `<div><div style="font-weight:600">Gapless playback</div>
    <div class="small muted">The next track is pre-buffered. True gapless needs gapless-encoded files, which provider streams are not.</div></div>`;
  crossfade.append(h("span", { class: "tag", text: "Auto" }));
  playCard.append(crossfade);

  // ── storage ──────────────────────────────────────────────────────────
  const storageCard = h("section", { class: "panel" });
  storageCard.append(h("div", { class: "section-title" }, h("h2", { text: "Storage & data" })));
  const rows: Array<[string, string]> = [
    ["Library database", info?.dbPath ?? "—"],
    ["Cache folder", info?.cacheDir ?? "—"],
    ["Local tracks indexed", String(info?.localFiles ?? 0)],
    ["Liked songs", String(info?.likes ?? 0)],
    ["Playlists", String(info?.playlists ?? 0)],
  ];
  for (const [label, value] of rows) {
    const r = h("div", { class: "row", style: "justify-content:space-between;gap:14px;padding:9px 0;border-bottom:1px solid var(--stroke);align-items:flex-start" });
    r.innerHTML = `<span class="small" style="font-weight:600;white-space:nowrap">${escapeHtml(label)}</span>
      <span class="small muted" style="text-align:right;word-break:break-all">${escapeHtml(value)}</span>`;
    storageCard.append(r);
  }
  const openData = h("button", { class: "btn", style: "margin-top:14px" });
  openData.innerHTML = `${icon("external", 16)}<span>Open data folder</span>`;
  openData.addEventListener("click", () => {
    void import("@tauri-apps/plugin-opener")
      .then((m) => m.revealItemInDir(info?.dbPath ?? ""))
      .catch((e: Error) => toast(e.message, "error"));
  });
  storageCard.append(openData);

  // ── playback diagnostics ─────────────────────────────────────────────
  // A stream that fails leaves nothing to look at: the media element reports a
  // number, not a reason. This surface exists so a failure can be described
  // precisely instead of guessed at — the resolved URL shape is the difference
  // between "the proxy never got a URL" and "the provider refused us".
  const diagCard = h("section", { class: "panel" });
  diagCard.append(h("div", { class: "section-title" }, h("h2", { text: "Playback diagnostics" })));
  const diagBody = h("div", {});
  diagCard.append(diagBody);

  const paintDiagnostics = (): void => {
    const snap = player.snapshot();
    const rows: Array<[string, string]> = [
      ["State", snap.error ? "failed" : snap.playing ? "playing" : snap.loading ? "loading" : "idle"],
      ["Track", snap.track ? `${snap.track.title} — ${snap.track.artist}` : "nothing loaded"],
      ["Source", snap.streamOrigin ?? "no stream resolved yet"],
      ["Format", snap.kind ?? "—"],
      ["Last error", snap.error ?? "none"],
    ];
    const wrap = h("div", {});
    for (const [label, value] of rows) {
      const r = h("div", {
        class: "row",
        style:
          "justify-content:space-between;gap:14px;padding:9px 0;border-bottom:1px solid var(--stroke);align-items:flex-start",
      });
      r.innerHTML = `<span class="small" style="font-weight:600;white-space:nowrap">${escapeHtml(label)}</span>
        <span class="small muted" style="text-align:right;word-break:break-all">${escapeHtml(value)}</span>`;
      wrap.append(r);
    }
    diagBody.replaceChildren(wrap);
  };
  paintDiagnostics();
  // The router has no teardown hook, but `isCurrent()` flips on navigation.
  // Self-unsubscribing when the view is no longer current stops the listener
  // outliving the DOM it paints into.
  const unsubscribe = player.subscribe(() => {
    if (!ctx.isCurrent()) {
      unsubscribe();
      return;
    }
    paintDiagnostics();
  });

  // ── privacy ──────────────────────────────────────────────────────────
  const privCard = h("section", { class: "panel" });
  privCard.append(h("div", { class: "section-title" }, h("h2", { text: "Privacy" })));
  privCard.append(
    h("p", {
      class: "small muted",
      style: "margin:0 0 14px;line-height:1.65",
      text: "Search queries go only to the providers that answer them. Your library, likes, playlists and history never leave this device. There is no account, no telemetry and no analytics endpoint in the code.",
    }),
  );
  const clearHistory = h("button", { class: "btn danger" });
  clearHistory.innerHTML = `${icon("trash", 16)}<span>Clear listening history</span>`;
  clearHistory.addEventListener("click", () => {
    void api
      .clearHistory()
      .then(() => toast("History cleared"))
      .catch((e: Error) => toast(e.message, "error"));
  });
  privCard.append(clearHistory);

  body.append(provCard, diagCard, playCard, storageCard, privCard);
  return root;
}

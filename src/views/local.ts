import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, errorState, loadingState, toast } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { pageHead } from "./helpers";
import { player } from "../core/player";
import { icon } from "../lib/icons";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { RouteContext } from "../router";
import type { Track } from "../lib/types";

/**
 * Local Music — scan folders, import files, search them, play offline.
 * Scanning is done by the Rust core (tags + embedded art); this screen only
 * drives it and reports exactly what happened.
 */
export async function localView(_ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead(
      "On this device",
      "Local music",
      "Point JustMusic at your folders — MP3, FLAC, M4A, WAV, OGG, Opus. Tags and cover art are read from the files themselves.",
    ),
  );

  const actions = h("div", { class: "row wrap", style: "gap:10px;margin-bottom:20px" });
  const addBtn = h("button", { class: "btn primary" });
  addBtn.innerHTML = `${icon("plus", 16)}<span>Add folder</span>`;
  const rescan = h("button", { class: "btn" });
  rescan.innerHTML = `${icon("refresh", 16)}<span>Rescan</span>`;
  actions.append(addBtn, rescan);
  root.append(actions);

  const foldersEl = h("div", { class: "row wrap", style: "gap:8px;margin-bottom:18px" });
  root.append(foldersEl);

  const searchRow = h("div", { class: "searchbox", style: "width:min(420px,100%);margin-bottom:18px" });
  searchRow.innerHTML = icon("search", 17);
  const searchInput = h("input", { type: "search", placeholder: "Filter your local library…" });
  searchRow.append(searchInput);
  root.append(searchRow);

  const status = h("div", { class: "small muted", style: "margin-bottom:12px" });
  const body = h("div", {});
  root.append(status, body);

  let currentList: TrackList | null = null;

  const renderTracks = (tracks: Track[]) => {
    currentList?.destroy();
    body.replaceChildren();
    if (tracks.length === 0) {
      body.append(
        emptyState(
          "No local music found",
          "Add a folder containing audio files. Nothing is uploaded — the files stay where they are.",
        ),
      );
      return;
    }
    const playAll = h("button", { class: "btn primary", style: "margin-bottom:14px" });
    playAll.innerHTML = `${icon("play", 16)}<span>Play all</span>`;
    playAll.addEventListener("click", () => void player.playQueue(tracks));
    currentList = new TrackList(tracks, { context: tracks, showProvider: false });
    body.append(playAll, currentList.el);
  };

  const loadFolders = async () => {
    const folders = await api.localFolders().catch(() => [] as string[]);
    foldersEl.replaceChildren();
    for (const folder of folders) {
      const chip = h("div", { class: "tag local", style: "display:flex;align-items:center;gap:8px;padding:6px 10px;text-transform:none;font-size:12px" });
      chip.append(h("span", { text: folder }));
      const x = h("button", { class: "icon-btn", style: "width:20px;height:20px", "aria-label": `Remove ${folder}` });
      x.innerHTML = icon("close", 13);
      x.addEventListener("click", () => {
        void api
          .removeLocalFolder(folder)
          .then(() => {
            toast("Folder removed from the library");
            void loadFolders();
            void loadTracks();
          })
          .catch((e: Error) => toast(e.message, "error"));
      });
      chip.append(x);
      foldersEl.append(chip);
    }
  };

  const loadTracks = async (query?: string) => {
    body.replaceChildren(loadingState("Reading your library"));
    try {
      const tracks = await api.localTracks(query, 1000);
      status.textContent = tracks.length ? `${tracks.length} files` : "";
      renderTracks(tracks);
    } catch (err) {
      body.replaceChildren(errorState("Could not read local music", (err as Error).message, () => void loadTracks(query)));
    }
  };

  const scan = async (path: string) => {
    const overlay = h("div", { class: "state" });
    overlay.innerHTML = `<div class="spinner"></div><p>Scanning ${escapeHtml(path)} and reading tags…</p>`;
    body.replaceChildren(overlay);
    try {
      const report = await api.scanFolder(path);
      toast(
        `Scanned ${report.filesFound} files — ${report.added} new, ${report.updated} updated${
          report.removed ? `, ${report.removed} removed` : ""
        }`,
        "success",
      );
      await loadFolders();
      await loadTracks(searchInput.value || undefined);
    } catch (err) {
      body.replaceChildren(errorState("Scan failed", (err as Error).message, () => void loadTracks()));
    }
  };

  addBtn.addEventListener("click", () => {
    void (async () => {
      try {
        const picked = await openDialog({ directory: true, multiple: true, title: "Choose folders with music" });
        if (!picked) return;
        const list = Array.isArray(picked) ? picked : [picked];
        for (const path of list) await scan(path);
      } catch (err) {
        toast(`Folder picker failed: ${(err as Error).message}`, "error");
      }
    })();
  });

  rescan.addEventListener("click", () => {
    void (async () => {
      const folders = await api.localFolders();
      if (folders.length === 0) {
        toast("Add a folder first", "error");
        return;
      }
      for (const folder of folders) await scan(folder);
    })();
  });

  let t: ReturnType<typeof setTimeout> | undefined;
  searchInput.addEventListener("input", () => {
    if (t) clearTimeout(t);
    t = setTimeout(() => void loadTracks(searchInput.value || undefined), 220);
  });

  await loadFolders();
  await loadTracks();
  return root;
}

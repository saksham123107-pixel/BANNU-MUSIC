import { api } from "../lib/ipc";
import { h } from "../lib/dom";
import { emptyState, errorState, loadingState, toast } from "../components/ui";
import { pageHead, runLoad } from "./helpers";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

/**
 * Folders: the list of directories the user has indexed for local music.
 * Adding a folder uses the native picker through the backend, so on Android it
 * opens the system directory picker and on Windows the folder dialog.
 */
export function foldersView(ctx: RouteContext): HTMLElement {
  const root = h("div", {});
  root.append(
    pageHead(
      "Local music",
      "Folders",
      "Every folder BANNU MUSIC indexes for your own files. Scanning reads tags and embedded artwork; nothing is uploaded.",
    ),
  );
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Reading folders"));

  const load = (): void => {
    body.replaceChildren(loadingState("Reading folders"));
    runLoad<Awaited<ReturnType<typeof api.localFolders>>>({
      fetch: () => api.localFolders(),
      isCurrent: ctx.isCurrent,
      onResult: (folders) => {
        body.replaceChildren();
        const bar = h("div", { class: "row", style: "gap:10px;margin-bottom:18px;flex-wrap:wrap" });
        const add = h("button", { class: "btn primary" });
        add.innerHTML = `${icon("plus", 15)}<span>Add folder</span>`;
        add.addEventListener("click", () => {
          void (async () => {
            try {
              // Native directory picker (Windows folder dialog / Android SAF).
              const { open } = await import("@tauri-apps/plugin-dialog");
              const picked = await open({ directory: true, multiple: false, title: "Choose a music folder" });
              const path = typeof picked === "string" ? picked : null;
              if (!path) return;
              add.disabled = true;
              add.innerHTML = `<div class="spinner"></div><span>Scanning…</span>`;
              const report = await api.scanFolder(path);
              toast(
                `Indexed ${report.added} file${report.added === 1 ? "" : "s"}${
                  report.removed ? `, removed ${report.removed}` : ""
                }`,
                "success",
              );
              ctx.navigate("local");
            } catch (e) {
              add.disabled = false;
              add.innerHTML = `${icon("plus", 15)}<span>Add folder</span>`;
              toast((e as Error).message ?? "Could not add that folder", "error");
            }
          })();
        });
        bar.append(add);
        body.append(bar);

        if (folders.length === 0) {
          body.append(
            emptyState(
              "No folders yet",
              "Add a folder of music and it appears in Local music, searchable and playable offline.",
            ),
          );
          return;
        }

        const list = h("div", { class: "tracklist" });
        for (const folder of folders) {
          const row = h("div", { class: "track-row" });
          const num = h("div", { class: "track-num" });
          num.innerHTML = icon("folder", 17);
          const text = h("div", { class: "track-text" });
          text.innerHTML = `<div class="track-title">${escapeFolder(folder)}</div>
            <div class="track-sub">Indexed for offline playback</div>`;
          const remove = h("button", { class: "icon-btn", title: "Stop indexing this folder" });
          remove.innerHTML = icon("trash", 16);
          remove.addEventListener("click", () => {
            void api
              .removeLocalFolder(folder)
              .then(() => {
                toast("Folder removed from the index");
                load();
              })
              .catch((e: Error) => toast(e.message, "error"));
          });
          const actions = h("div", { class: "row-actions", style: "opacity:1" });
          actions.append(remove);
          row.append(num, text, h("div", { class: "track-tags" }), h("div"), actions);
          list.append(row);
        }
        body.append(list);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not read folders", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(errorState("Folders are slow to answer", "The database did not respond.", retry)),
      timeoutMs: 12_000,
    });
  };

  void load();
  return root;
}

function escapeFolder(path: string): string {
  return path.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

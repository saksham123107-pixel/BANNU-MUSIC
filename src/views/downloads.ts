import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, errorState, loadingState, openModal, closeModal, toast } from "../components/ui";
import { pageHead } from "./helpers";
import { icon } from "../lib/icons";
import { player } from "../core/player";
import { formatBytes, formatDate, toPlayableUrl } from "../lib/format";
import type { RouteContext } from "../router";

/**
 * Downloads — audible offline content only.
 *
 * Deezer/iTunes previews can genuinely be saved (the provider serves them for
 * offline use). Audius full tracks cannot: the licence is streaming-only, so the
 * screen states that plainly instead of offering a broken button.
 */
export async function downloadsView(_ctx: RouteContext): Promise<HTMLElement> {
  const root = h("div", {});
  root.append(
    pageHead(
      "Offline",
      "Downloads",
      "Saved previews play with no connection. Full streaming tracks stay online — their licence covers streaming, not copies.",
    ),
  );

  const summary = h("div", { class: "row", style: "justify-content:space-between;margin-bottom:16px;flex-wrap:wrap;gap:10px" });
  const body = h("div", {});
  root.append(summary, body);
  body.append(loadingState("Checking your downloads"));

  const refresh = async () => {
    body.replaceChildren(loadingState("Checking your downloads"));
    try {
      const data = await api.downloads();
      body.replaceChildren();
      summary.replaceChildren(h("div", { class: "small muted", text: `${data.entries.length} files · ${formatBytes(data.totalBytes)}` }));
      if (data.entries.length === 0) {
        body.append(emptyState("Nothing downloaded yet", "Use the ⋯ menu on a 30-second preview and choose “Download preview”."));
        return;
      }
      const clear = h("button", { class: "btn danger" });
      clear.innerHTML = `${icon("trash", 16)}<span>Remove all</span>`;
      clear.addEventListener("click", () => {
        const confirm = h("button", { class: "btn danger", text: "Remove all downloads" });
        confirm.addEventListener("click", () => {
          void api
            .clearDownloads()
            .then(() => {
              closeModal();
              toast("Downloads cleared");
              void refresh();
            })
            .catch((e: Error) => toast(e.message, "error"));
        });
        openModal("Remove all downloads?", "The saved preview files will be deleted. You can download them again later.", h("div", { class: "modal-actions" }, confirm));
      });
      summary.append(clear);

      const list = h("div", { class: "tracklist" });
      for (const entry of data.entries) {
        const row = h("div", { class: "track-row" });
        const iconBox = h("div", { class: "track-num" });
        iconBox.innerHTML = icon("download", 17);
        const text = h("div", { class: "track-text" });
        text.innerHTML = `<div class="track-title">${escapeHtml(entry.track?.title ?? entry.file)}</div>
          <div class="track-sub">${escapeHtml(entry.track?.artist ?? "Saved preview")} · ${formatBytes(entry.bytes)} · ${formatDate(entry.cachedAt)}</div>`;
        const tag = h("div", { class: "track-tags" });
        tag.innerHTML = `<span class="tag preview">30s</span>`;
        const actions = h("div", { class: "row-actions", style: "opacity:1" });
        const play = h("button", { class: "icon-btn", title: "Play offline copy" });
        play.innerHTML = icon("play", 17);
        if (entry.track) {
          play.addEventListener("click", () => {
            void api
              .cachedTrackUrl(entry.trackId)
              .then((url) => {
                const audio = new Audio(toPlayableUrl(url));
                void audio.play();
              })
              .catch((e: Error) => toast(e.message, "error"));
            });
        } else {
          play.disabled = true;
        }
        const rm = h("button", { class: "icon-btn", title: "Delete" });
        rm.innerHTML = icon("trash", 17);
        rm.addEventListener("click", () => {
          void api
            .removeDownload(entry.trackId)
            .then(() => void refresh())
            .catch((e: Error) => toast(e.message, "error"));
        });
        actions.append(play, rm);
        // 4 grid children + the absolutely-positioned action overlay.
        row.append(iconBox, text, tag, h("div"), actions);
        list.append(row);
      }
      body.append(list);
    } catch (err) {
      body.replaceChildren(errorState("Could not read downloads", (err as Error).message, () => void refresh()));
    }
  };

  void player; // keep the import meaningful for future "play all offline"
  await refresh();
  return root;
}

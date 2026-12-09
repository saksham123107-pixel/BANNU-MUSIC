import { api } from "../lib/ipc";
import { escapeHtml, h } from "../lib/dom";
import { emptyState, errorState, loadingState, openModal, closeModal, toast } from "../components/ui";
import { TrackList } from "../components/tracklist";
import { artworkEl } from "../lib/dom";
import { artworkFallback, initials } from "../lib/format";
import { pageHead, runLoad } from "./helpers";
import { player } from "../core/player";
import { icon } from "../lib/icons";
import type { RouteContext } from "../router";

export function playlistsView(ctx: RouteContext): HTMLElement | Promise<HTMLElement> {
  if (ctx.param) return playlistDetail(ctx, ctx.param);

  const root = h("div", {});
  const head = pageHead("Your music", "Playlists", "Playlists you build. They live in your local database and survive restarts.");
  root.append(head);

  const createBtn = h("button", { class: "btn primary", style: "margin-bottom:22px" });
  createBtn.innerHTML = `${icon("plus", 16)}<span>New playlist</span>`;
  createBtn.addEventListener("click", () => newPlaylistDialog(() => void ctx.navigate("playlists")));
  root.append(createBtn);

  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading playlists"));

  const load = (): void => {
    body.replaceChildren(loadingState("Loading playlists"));
    runLoad<Awaited<ReturnType<typeof api.playlists>>>({
      fetch: () => api.playlists(),
      isCurrent: ctx.isCurrent,
      onResult: (playlists) => {
        body.replaceChildren();
        if (playlists.length === 0) {
          body.append(
            emptyState(
              "No playlists yet",
              "Create one, then add songs from any list with the + button.",
              createBtn.cloneNode(true) as HTMLElement,
            ),
          );
          (body.querySelector(".state .btn") as HTMLElement | null)?.addEventListener("click", () =>
            newPlaylistDialog(() => void ctx.navigate("playlists")),
          );
          return;
        }
        const grid = h("div", { class: "grid album-cards" });
        for (const p of playlists) {
          const card = h("button", { class: "card" });
          const art = h("div", { class: "art" });
          art.append(
            artworkEl(
              p.artwork,
              `${p.name} cover`,
              artworkFallback({ title: p.name, artist: "" }),
              initials(p.name),
            ),
          );
          card.append(
            art,
            h("div", { class: "title", text: p.name }),
            h("div", { class: "meta", text: `${p.trackCount} tracks` }),
          );
          card.addEventListener("click", () => ctx.navigate("playlist", p.id));
          grid.append(card);
        }
        body.append(grid);
      },
      onError: (message, retry) => body.replaceChildren(errorState("Could not load playlists", message, retry)),
      onTimeout: (retry) =>
        body.replaceChildren(
          errorState("Playlists are slow to answer", "The database did not respond in time.", retry),
        ),
      timeoutMs: 12_000,
    });
  };

  void load();
  return root;
}

async function playlistDetail(ctx: RouteContext, id: string): Promise<HTMLElement> {
  const root = h("div", {});
  const body = h("div", {});
  root.append(body);
  body.append(loadingState("Loading playlist"));

  try {
    const [playlists, tracks] = await Promise.all([api.playlists(), api.playlistTracks(id)]);
    const playlist = playlists.find((p) => p.id === id);
    if (!playlist) {
      body.replaceChildren(emptyState("Playlist not found", "It may have been deleted."));
      return root;
    }
    body.replaceChildren();
    const head = h("div", { class: "page-head", style: "display:flex;align-items:flex-end;gap:24px;flex-wrap:wrap" });
    const art = h("div", {
      style: "width:180px;height:180px;border-radius:18px;flex-shrink:0;display:grid;place-items:center;font-size:44px;font-weight:800;background:linear-gradient(135deg,#312e81,#831843);box-shadow:0 40px 70px -34px #000",
    });
    art.textContent = playlist.name.slice(0, 2).toUpperCase();
    const info = h("div", {});
    info.innerHTML = `<div class="eyebrow">Playlist</div><h1 style="margin:6px 0 8px">${escapeHtml(playlist.name)}</h1>
      <p style="margin:0">${tracks.length} tracks · ${tracks.reduce((a, t) => a + t.durationMs, 0) / 60000 > 0 ? Math.round(tracks.reduce((a, t) => a + t.durationMs, 0) / 60000) : 0} min</p>`;
    head.append(art, info);

    const actions = h("div", { class: "row", style: "margin-top:14px;gap:10px;flex-wrap:wrap" });
    const playAll = h("button", { class: "btn primary" });
    playAll.innerHTML = `${icon("play", 16)}<span>Play</span>`;
    playAll.disabled = tracks.length === 0;
    playAll.addEventListener("click", () => void player.playQueue(tracks));
    const rename = h("button", { class: "btn" });
    rename.innerHTML = `${icon("edit", 16)}<span>Rename</span>`;
    rename.addEventListener("click", () => {
      const input = h("input", { class: "input", type: "text", value: playlist.name });
      const save = h("button", { class: "btn primary", text: "Save" });
      save.addEventListener("click", () => {
        void api
          .renamePlaylist(id, input.value)
          .then(() => {
            closeModal();
            void ctx.navigate("playlist", id);
          })
          .catch((e: Error) => toast(e.message, "error"));
      });
      openModal("Rename playlist", "Give this playlist a new name.", h("div", {}, input, h("div", { class: "modal-actions" }, save)));
    });
    const del = h("button", { class: "btn danger" });
    del.innerHTML = `${icon("trash", 16)}<span>Delete</span>`;
    del.addEventListener("click", () => {
      const confirm = h("button", { class: "btn danger", text: "Delete permanently" });
      confirm.addEventListener("click", () => {
        void api
          .deletePlaylist(id)
          .then(() => {
            closeModal();
            toast("Playlist deleted");
            ctx.navigate("playlists");
          })
          .catch((e: Error) => toast(e.message, "error"));
      });
      openModal("Delete playlist?", `“${playlist.name}” will be removed from your library.`, h("div", { class: "modal-actions" }, confirm));
    });
    actions.append(playAll, rename, del);
    head.append(actions);
    body.append(head);

    if (tracks.length === 0) {
      body.append(emptyState("This playlist is empty", "Add songs with the + button on any track."));
      return root;
    }
    body.append(
      new TrackList(tracks, {
        context: tracks,
        onRemove: (track) => {
          void api
            .removeFromPlaylist(id, track.id)
            .then(() => ctx.navigate("playlist", id))
            .catch((e: Error) => toast(e.message, "error"));
        },
      }).el,
    );
  } catch (err) {
    body.replaceChildren(errorState("Could not load this playlist", (err as Error).message, () => void ctx.navigate("playlists")));
  }
  return root;
}

export function newPlaylistDialog(onCreated: () => void): void {
  const input = h("input", { class: "input", type: "text", placeholder: "Playlist name" });
  const create = h("button", { class: "btn primary", text: "Create" });
  create.addEventListener("click", () => {
    const name = input.value.trim();
    if (!name) {
      toast("Give the playlist a name", "error");
      return;
    }
    void api
      .createPlaylist(name)
      .then(() => {
        closeModal();
        toast("Playlist created", "success");
        onCreated();
      })
      .catch((e: Error) => toast(e.message, "error"));
  });
  openModal("New playlist", "Name it, then add songs from any track list.", h("div", {}, input, h("div", { class: "modal-actions" }, create)));
}

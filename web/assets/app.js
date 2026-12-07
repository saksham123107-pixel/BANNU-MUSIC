/* BANU MUSIC — client.
 *
 * Design goals:
 *  - sub-100 ms perceived actions: render from cache instantly, then reconcile;
 *  - audio starts on the first reliable byte (Range requests + preload=auto);
 *  - one small JSON call per screen, no framework, no build step.
 */
(() => {
  "use strict";

  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];

  const state = {
    token: localStorage.getItem("banu.token") || "",
    user: null,
    view: "home",
    tracks: new Map(),       // id -> track
    queue: [],               // track ids
    index: 0,
    playing: false,
    viewHistory: [],
    likes: new Set(),
    playlists: [],
    homeData: null,
    searchAbort: null,
    audio: null,
    demoCache: null,
  };

  const audio = $("#audio");
  state.audio = audio;

  /* ───────────────────────── api ───────────────────────── */

  async function api(path, opts = {}) {
    const headers = { "Content-Type": "application/json" };
    if (state.token) headers.Authorization = "Bearer " + state.token;
    const t0 = performance.now();
    const res = await fetch(path, {
      method: opts.method || "GET",
      headers,
      body: opts.body ? JSON.stringify(opts.body) : undefined,
      signal: opts.signal,
    });
    const ms = Math.round(performance.now() - t0);
    noteLatency(ms);
    const text = await res.text();
    let data = null;
    try { data = text ? JSON.parse(text) : null; } catch { /* keep null */ }
    if (!res.ok) {
      const msg = (data && data.error) || `Request failed (${res.status})`;
      throw Object.assign(new Error(msg), { status: res.status, data });
    }
    return data;
  }

  function noteLatency(ms) {
    const pill = $("#latency-pill");
    const v = $("#latency-value");
    const f = $("#foot-latency");
    if (v) v.textContent = ms;
    if (f) f.textContent = `${ms} ms round trip`;
    if (pill) pill.classList.toggle("warn", ms > 250);
  }

  /* ───────────────────────── helpers ───────────────────────── */

  const fmt = (ms) => {
    if (!isFinite(ms) || ms <= 0) return "0:00";
    const s = Math.floor(ms / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const cover = (id) => `/api/cover/${encodeURIComponent(id)}`;

  function toast(msg) {
    const el = $("#toast");
    el.textContent = msg;
    el.hidden = false;
    clearTimeout(toast._t);
    toast._t = setTimeout(() => { el.hidden = true; }, 2200);
  }

  function remember(tracks) {
    for (const t of tracks || []) state.tracks.set(t.id, t);
  }

  /* ───────────────────────── audio ───────────────────────── */

  // Tracks without a licensed stream get a generated demo clip for their genre.
  async function demoMap() {
    if (state.demoCache) return state.demoCache;
    const r = await fetch("/media/demo/index.json").then((x) => x.ok ? x.json() : {}).catch(() => ({}));
    state.demoCache = r;
    return r;
  }

  async function srcFor(track) {
    if (track && track.audio) return track.audio;
    const map = await demoMap();
    const file = map[track.genre] || "/media/demo/demo01.wav";
    return file;
  }

  async function load(track, autoplay = true) {
    if (!track) return;
    const src = await srcFor(track);
    if (audio.dataset.trackId !== track.id || audio.src !== new URL(src, location.href).href) {
      audio.src = src;
      audio.dataset.trackId = track.id;
      audio.load();
    }
    $("#now-art").style.backgroundImage = `url("${cover(track.id)}")`;
    $("#now-title").textContent = track.title;
    $("#now-artist").textContent = `${track.artist} · ${track.album}`;
    $("#t-total").textContent = fmt(track.durationMs);
    $("#now-like").classList.toggle("liked", state.likes.has(track.id));
    highlightPlaying();
    if (autoplay) {
      try { await audio.play(); } catch { /* autoplay policy: user will tap play */ }
    }
  }

  function setPlaying(p) {
    state.playing = p;
    $("#player").classList.toggle("is-playing", p);
    // Keep multi-device / multi-tab players in step with the shared queue.
    api("/api/queue/play", { method: "POST", body: { playing: p } }).catch(() => {});
  }

  audio.addEventListener("timeupdate", () => {
    const d = audio.duration * 1000 || 0;
    const p = d ? (audio.currentTime * 1000) / d : 0;
    $("#seek-fill").style.width = `${Math.min(100, p * 100)}%`;
    $("#t-now").textContent = fmt(audio.currentTime * 1000);
  });
  audio.addEventListener("play", () => { state.playing = true; $("#player").classList.add("is-playing"); });
  audio.addEventListener("pause", () => { state.playing = false; $("#player").classList.remove("is-playing"); });
  audio.addEventListener("ended", () => next(true));

  /* ───────────────────────── queue ───────────────────────── */

  async function playList(trackIds, startIndex = 0, context = "playlist") {
    state.queue = [...trackIds];
    state.index = startIndex;
    const track = state.tracks.get(state.queue[state.index]);
    await load(track, true);
    api("/api/queue", { method: "POST", body: { trackIds: state.queue, index: startIndex, context } }).catch(() => {});
    recordPlay(track);
    renderQueueDrawer();
  }

  let playTimer = null;
  function recordPlay(track) {
    if (!track) return;
    clearTimeout(playTimer);
    playTimer = setTimeout(() => {
      api("/api/me/play", { method: "POST", body: { trackId: track.id, ms: track.durationMs } })
        .then(() => { track.plays = (track.plays || 0) + 1; })
        .catch(() => {});
    }, 1200);
  }

  async function next(auto = false) {
    if (!state.queue.length) return;
    state.index = (state.index + 1) % state.queue.length;
    const t = state.tracks.get(state.queue[state.index]);
    await load(t, true);
    recordPlay(t);
    renderQueueDrawer();
    if (auto && state.index === 0) { /* looped */ }
  }
  async function prev() {
    if (!state.queue.length) return;
    if (audio.currentTime > 3) { audio.currentTime = 0; return; }
    state.index = (state.index - 1 + state.queue.length) % state.queue.length;
    const t = state.tracks.get(state.queue[state.index]);
    await load(t, true);
    renderQueueDrawer();
  }

  function highlightPlaying() {
    const cur = state.queue[state.index];
    $$(".track").forEach((el) => el.classList.toggle("playing", el.dataset.id === cur));
  }

  function renderQueueDrawer() {
    const body = $("#drawer-body");
    if (!body) return;
    if (!state.queue.length) {
      body.innerHTML = `<div class="empty">Nothing queued yet. Play something from Home.</div>`;
      return;
    }
    body.innerHTML = `<div class="tracklist">${state.queue.map((id, i) => {
      const t = state.tracks.get(id);
      if (!t) return "";
      return `<div class="track ${i === state.index ? "playing" : ""}" data-id="${t.id}" data-qi="${i}">
        <span class="tk-index">${i + 1}</span>
        <div class="tk-main"><div class="tk-text">
          <div class="tk-title">${esc(t.title)}</div>
          <div class="tk-artist">${esc(t.artist)}</div>
        </div></div>
        <span class="tk-dur">${fmt(t.durationMs)}</span><span></span>
      </div>`;
    }).join("")}</div>`;
    $$(".track", body).forEach((el) => el.addEventListener("click", () => {
      state.index = Number(el.dataset.qi);
      load(state.tracks.get(state.queue[state.index]), true);
      renderQueueDrawer();
    }));
  }

  /* ───────────────────────── library actions ───────────────────────── */

  async function toggleLike(trackId) {
    if (!state.token) { openAuth(); return; }
    const liked = !state.likes.has(trackId);
    if (liked) state.likes.add(trackId); else state.likes.delete(trackId);
    paintLikes();
    try {
      await api(`/api/like/${encodeURIComponent(trackId)}`, { method: "POST", body: { liked } });
      toast(liked ? "Added to Liked Songs" : "Removed from Liked Songs");
    } catch (e) {
      if (liked) state.likes.delete(trackId); else state.likes.add(trackId);
      paintLikes();
      toast(e.message);
    }
  }

  function paintLikes() {
    $$("[data-like]").forEach((b) => b.classList.toggle("liked", state.likes.has(b.dataset.like)));
    const cur = state.queue[state.index];
    $("#now-like").classList.toggle("liked", cur ? state.likes.has(cur) : false);
  }

  async function addToPlaylist(trackId) {
    if (!state.token) { openAuth(); return; }
    if (!state.playlists.length) {
      const name = prompt("Name your first playlist", "My Playlist");
      if (!name) return;
      await api("/api/playlists", { method: "POST", body: { name } });
      await loadPlaylists();
      toast("Playlist created");
      return;
    }
    const list = state.playlists.map((p, i) => `${i + 1}. ${p.name}`).join("\n");
    const pick = prompt(`Add to playlist:\n${list}\n\nEnter a number (or a new name):`, "1");
    if (!pick) return;
    let target = state.playlists[Number(pick) - 1];
    if (!target) {
      const created = await api("/api/playlists", { method: "POST", body: { name: pick } });
      await loadPlaylists();
      target = state.playlists.find((p) => p.id === created.id);
    }
    if (!target) return;
    await api("/api/playlist/tracks", { method: "POST", body: { playlistId: target.id, action: "add", trackId } });
    toast(`Added to ${target.name}`);
    loadPlaylists();
  }

  /* ───────────────────────── rendering ───────────────────────── */

  const trackRow = (t, i, ctx) => `
    <div class="track" data-id="${t.id}" data-ctx="${ctx}" data-i="${i}" tabindex="0">
      <span class="tk-index">${i + 1}</span>
      <svg class="tk-play" viewBox="0 0 24 24"><path d="M8 4.5v15l12-7.5z"/></svg>
      <div class="tk-main">
        <img src="${cover(t.id)}" alt="" loading="lazy" />
        <div class="tk-text">
          <div class="tk-title">${esc(t.title)}${t.explicit ? '<span class="explicit">E</span>' : ""}</div>
          <div class="tk-artist">${esc(t.artist)}${t.plays ? ` · ${t.plays} play${t.plays > 1 ? "s" : ""}` : ""}</div>
        </div>
      </div>
      <span class="tk-dur">${fmt(t.durationMs)}</span>
      <span class="tk-actions">
        <button class="icon-btn ${state.likes.has(t.id) ? "liked" : ""}" data-like="${t.id}" title="Like" aria-label="Like">
          <svg viewBox="0 0 24 24"><path d="M12 21s-7-4.6-9.2-8.6C1.2 9.1 2.6 5.5 6 5.1c2-.2 3.6.9 4.5 2.3h3c.9-1.4 2.5-2.5 4.5-2.3 3.4.4 4.8 4 3.2 7.3C19 16.4 12 21 12 21z"/></svg>
        </button>
        <button class="icon-btn" data-add="${t.id}" title="Add to playlist" aria-label="Add to playlist">
          <svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>
        </button>
      </span>
    </div>`;

  function bindTracks(root) {
    $$(".track", root).forEach((el) => {
      const id = el.dataset.id;
      el.addEventListener("click", (ev) => {
        if (ev.target.closest("[data-like],[data-add]")) return;
        const ctxIds = JSON.parse(el.dataset.list || "null");
        const list = ctxIds && ctxIds.length ? ctxIds : state.trackOrder || [id];
        playList(list, Math.max(0, list.indexOf(id)), el.dataset.ctx || "list");
      });
    });
    $$("[data-like]", root).forEach((b) => b.addEventListener("click", (e) => {
      e.stopPropagation(); toggleLike(b.dataset.like);
    }));
    $$("[data-add]", root).forEach((b) => b.addEventListener("click", (e) => {
      e.stopPropagation(); addToPlaylist(b.dataset.add);
    }));
  }

  // Give every row its full context list so clicking starts the whole list.
  function tracklistHtml(tracks, ctx) {
    state.trackOrder = tracks.map((t) => t.id);
    const ids = JSON.stringify(state.trackOrder);
    return `<div class="tracklist">${tracks.map((t, i) => trackRow(t, i, ctx).replace('tabindex="0"', `tabindex="0" data-list='${ids}'`)).join("")}</div>`;
  }

  const cardHtml = (t) => `
    <div class="card" data-card="${t.id}">
      <img src="${cover(t.id)}" alt="" loading="lazy" />
      <div class="ct">${esc(t.title)}</div>
      <div class="cs">${esc(t.artist)}</div>
      <button class="play-fab" data-play="${t.id}" aria-label="Play ${esc(t.title)}"><svg viewBox="0 0 24 24"><path d="M8 4.5v15l12-7.5z"/></svg></button>
    </div>`;

  function bindCards(root) {
    $$("[data-play]", root).forEach((b) => b.addEventListener("click", (e) => {
      e.stopPropagation();
      const id = b.dataset.play;
      const row = b.closest(".cards");
      const ids = row ? $$("[data-card]", row).map((c) => c.dataset.card) : [id];
      playList(ids, Math.max(0, ids.indexOf(id)), "row");
    }));
    $$("[data-card]", root).forEach((c) => c.addEventListener("click", () => openTrack(c.dataset.card)));
  }

  function row(title, tracks, kind = "row") {
    if (!tracks || !tracks.length) return "";
    return `<section class="row">
      <div class="row-head"><h2>${esc(title)}</h2></div>
      <div class="cards">${tracks.map(cardHtml).join("")}</div>
    </section>`;
  }

  /* ───────── views ───────── */

  async function renderHome() {
    const view = $("#view");
    if (!state.homeData) {
      view.innerHTML = `<div class="row"><div class="skeleton" style="height:160px"></div></div>
        <div class="row"><div class="skeleton" style="height:190px"></div></div>`;
    }
    const data = await api("/api/home");
    state.homeData = data;
    const topIds = data.rows[0] ? data.rows[0].tracks.map((t) => t.id) : [];
    remember(data.rows.flatMap((r) => r.tracks));
    remember(data.albums.map((a) => ({ id: a.id, title: a.title, artist: a.artist })));
    renderLibraryNav();
    view.innerHTML = `
      <div class="hero">
        <h1>${esc(data.greeting)}${state.user ? ", " + esc(state.user.name.split(" ")[0]) : ""}.</h1>
        <p>Every genre, every mood — ${data.rows.reduce((n, r) => n + r.tracks.length, 0)}+ curated picks served by the Rust engine with no round-trip overhead.</p>
        <div class="cta">
          <button class="primary-btn" id="hero-play">▶ Play Trending</button>
          <button class="ghost-btn" id="hero-shuffle">Shuffle everything</button>
        </div>
      </div>
      ${data.rows.map((r) => row(r.title, r.tracks, r.kind)).join("")}
      <section class="row"><div class="row-head"><h2>Popular albums</h2></div>
        <div class="cards">${data.albums.map((a) => `<div class="card" data-album="${a.id}"><img src="${cover(a.id)}" alt="" loading="lazy" /><div class="ct">${esc(a.title)}</div><div class="cs">${esc(a.artist)} · ${a.year}</div></div>`).join("")}</div>
      </section>
      <section class="row"><div class="row-head"><h2>Artists to watch</h2></div>
        <div class="cards">${data.artists.map((a) => `<div class="card" data-artist="${a.id}"><img src="${cover(a.id)}" alt="" loading="lazy" style="border-radius:50%" /><div class="ct">${esc(a.name)}</div><div class="cs">${fmtListeners(a.monthlyListeners)} monthly</div></div>`).join("")}</div>
      </section>`;
    bindCards(view);
    $$("[data-album]", view).forEach((c) => c.addEventListener("click", () => openAlbum(c.dataset.album)));
    $$("[data-artist]", view).forEach((c) => c.addEventListener("click", () => openArtist(c.dataset.artist)));
    $("#hero-play").addEventListener("click", () => playList(topIds, 0, "trending"));
    $("#hero-shuffle").addEventListener("click", () => {
      const all = data.rows.flatMap((r) => r.tracks.map((t) => t.id));
      const shuffled = all.sort(() => Math.random() - 0.5);
      playList(shuffled, 0, "shuffle");
    });
  }

  function fmtListeners(n) {
    if (n >= 1e6) return (n / 1e6).toFixed(1).replace(/\.0$/, "") + "M";
    if (n >= 1e3) return Math.round(n / 1e3) + "K";
    return String(n);
  }

  async function renderSearch() {
    const view = $("#view");
    view.innerHTML = `
      <section class="row"><div class="row-head"><h2>Browse all</h2></div>
        <div class="tiles" id="genre-tiles"><div class="skeleton" style="height:92px"></div><div class="skeleton" style="height:92px"></div><div class="skeleton" style="height:92px"></div></div>
      </section>`;
    const data = await api("/api/browse");
    const hues = [268, 330, 12, 190, 45, 300, 160, 220, 280, 100, 350, 205];
    $("#genre-tiles").innerHTML = data.genres.map((g, i) => `
      <div class="tile" data-genre="${esc(g.name)}" style="background:linear-gradient(135deg,hsl(${hues[i % hues.length]},72%,42%),hsl(${(hues[i % hues.length] + 40) % 360},70%,26%))">
        <span>${esc(g.name)}</span>
      </div>`).join("");
    $$("[data-genre]").forEach((t) => t.addEventListener("click", () => openGenre(t.dataset.genre)));
    $("#search-input").focus();
  }

  async function runSearch(q) {
    const view = $("#view");
    if (!q.trim()) { renderSearch(); return; }
    if (state.searchAbort) state.searchAbort.abort();
    state.searchAbort = new AbortController();
    let data;
    try {
      data = await api(`/api/search?q=${encodeURIComponent(q)}&limit=30`, { signal: state.searchAbort.signal });
    } catch (e) { if (e.name !== "AbortError") toast(e.message); return; }
    remember(data.tracks); remember(data.albums);
    const parts = [];
    if (data.top) {
      parts.push(`<section class="row"><div class="row-head"><h2>Top result</h2></div>
        <div class="card" data-card="${data.top.id}" style="max-width:260px">
          <img src="${cover(data.top.id)}" alt="" />
          <div class="ct">${esc(data.top.title)}</div><div class="cs">${esc(data.top.artist)} · ${esc(data.top.genre)}</div>
        </div></section>`);
    }
    if (data.tracks.length) parts.push(`<section class="row"><div class="row-head"><h2>Songs</h2><button data-all="${esc(q)}">See all ${data.tracks.length}</button></div>${tracklistHtml(data.tracks, "search")}</section>`);
    if (data.artists.length) parts.push(`<section class="row"><div class="row-head"><h2>Artists</h2></div><div class="cards">${data.artists.map((a) => `<div class="card" data-artist="${a.id}"><img src="${cover(a.id)}" alt="" style="border-radius:50%"/><div class="ct">${esc(a.name)}</div><div class="cs">${fmtListeners(a.monthlyListeners)} monthly</div></div>`).join("")}</div></section>`);
    if (data.albums.length) parts.push(`<section class="row"><div class="row-head"><h2>Albums</h2></div><div class="cards">${data.albums.map((a) => `<div class="card" data-album="${a.id}"><img src="${cover(a.id)}" alt=""/><div class="ct">${esc(a.title)}</div><div class="cs">${esc(a.artist)}</div></div>`).join("")}</div></section>`);
    if (!parts.length) parts.push(`<div class="empty">No results for “${esc(q)}”. Try an artist, mood or genre.</div>`);
    view.innerHTML = parts.join("");
    bindTracks(view); bindCards(view);
    $$("[data-artist]", view).forEach((c) => c.addEventListener("click", () => openArtist(c.dataset.artist)));
    $$("[data-album]", view).forEach((c) => c.addEventListener("click", () => openAlbum(c.dataset.album)));
  }

  async function renderLibrary() {
    const view = $("#view");
    const pls = state.token ? await api("/api/playlists").catch(() => []) : [];
    state.playlists = pls;
    renderLibraryNav();
    let lib = { likedTracks: [], playlists: [], topGenres: [] };
    let recent = { tracks: [] };
    if (state.token) {
      [lib, recent] = await Promise.all([
        api("/api/me/library").catch(() => lib),
        api("/api/me/recent").catch(() => recent),
      ]);
      remember(lib.likedTracks); remember(recent.tracks);
      lib.likedTracks.forEach((t) => state.likes.add(t.id));
    }
    const head = state.token
      ? `<div class="hero"><h1>Your Library</h1><p>${lib.likedTracks.length} liked songs · ${lib.playlists.length} playlists${lib.topGenres.length ? " · top genre: " + esc(lib.topGenres[0].name) : ""}</p>
         <div class="cta"><button class="primary-btn" id="play-liked">▶ Play liked</button>
         <button class="ghost-btn" id="import-btn">Import from Spotify CSV</button></div></div>`
      : `<div class="hero"><h1>Sign in to sync</h1><p>Likes, playlists, listening history and your top genres — across phone and PC.</p>
         <div class="cta"><button class="primary-btn" id="signin-cta">Sign in / Sign up</button></div></div>`;

    view.innerHTML = `${head}
      ${recent.tracks.length ? `<section class="row"><div class="row-head"><h2>Recently played</h2></div><div class="cards">${recent.tracks.slice(0, 12).map(cardHtml).join("")}</div></section>` : ""}
      ${state.token ? `<section class="row"><div class="row-head"><h2>Liked Songs</h2><button id="new-pl">+ New playlist</button></div>
        ${lib.likedTracks.length ? tracklistHtml(lib.likedTracks, "liked") : '<div class="empty">Tap the heart on any song to save it here.</div>'}</section>` : ""}
      ${pls.length ? `<section class="row"><div class="row-head"><h2>Playlists</h2></div><div class="cards">${pls.map((p) => `<div class="card" data-pl="${p.id}"><img src="${cover(p.id)}" alt=""/><div class="ct">${esc(p.name)}</div><div class="cs">${p.trackCount} songs</div></div>`).join("")}</div></section>` : ""}`;
    bindTracks(view); bindCards(view);
    $$("[data-pl]", view).forEach((c) => c.addEventListener("click", () => openPlaylist(c.dataset.pl)));
    const sl = $("#signin-cta"); if (sl) sl.addEventListener("click", () => openAuth("login"));
    const pl = $("#play-liked"); if (pl) pl.addEventListener("click", () => playList(lib.likedTracks.map((t) => t.id), 0, "liked"));
    const npl = $("#new-pl"); if (npl) npl.addEventListener("click", newPlaylist);
    const imp = $("#import-btn"); if (imp) imp.addEventListener("click", importCsv);
  }

  async function openAlbum(id) {
    const data = await api(`/api/album/${encodeURIComponent(id)}`);
    remember(data.tracks);
    const a = data.album;
    const ids = data.tracks.map((t) => t.id);
    $("#view").innerHTML = `
      <div class="detail-head">
        <img src="${cover(a.id)}" alt="" />
        <div class="detail-meta">
          <div class="kicker">Album</div>
          <h1>${esc(a.title)}</h1>
          <div class="sub">${esc(a.artist)} · ${a.year} · ${a.trackCount} songs</div>
        </div>
      </div>
      <div class="detail-actions"><button class="primary-btn" id="play-album">▶ Play</button>
      <button class="ghost-btn" id="queue-album">Add to queue</button></div>
      ${tracklistHtml(data.tracks, "album")}`;
    bindTracks($("#view"));
    $("#play-album").addEventListener("click", () => playList(ids, 0, "album"));
    $("#queue-album").addEventListener("click", () => enqueue(ids));
  }

  async function openArtist(id) {
    const data = await api(`/api/artist/${encodeURIComponent(id)}`);
    remember(data.topTracks);
    const a = data.artist;
    const ids = data.topTracks.map((t) => t.id);
    $("#view").innerHTML = `
      <div class="detail-head">
        <img src="${cover(a.id)}" alt="" style="border-radius:50%" />
        <div class="detail-meta">
          <div class="kicker">Artist</div>
          <h1>${esc(a.name)}</h1>
          <div class="sub">${fmtListeners(a.monthlyListeners)} monthly listeners · ${esc(a.genres.join(", "))}</div>
        </div>
      </div>
      <div class="detail-actions"><button class="primary-btn" id="play-artist">▶ Play</button>
      <button class="ghost-btn" id="queue-artist">Add to queue</button></div>
      <section class="row"><div class="row-head"><h2>Popular</h2></div>${tracklistHtml(data.topTracks, "artist")}</section>
      ${data.albums.length ? `<section class="row"><div class="row-head"><h2>Albums</h2></div><div class="cards">${data.albums.map((al) => `<div class="card" data-album="${al.id}"><img src="${cover(al.id)}" alt=""/><div class="ct">${esc(al.title)}</div><div class="cs">${al.year}</div></div>`).join("")}</div></section>` : ""}`;
    bindTracks($("#view")); bindCards($("#view"));
    $$("[data-album]").forEach((c) => c.addEventListener("click", () => openAlbum(c.dataset.album)));
    $("#play-artist").addEventListener("click", () => playList(ids, 0, "artist"));
    $("#queue-artist").addEventListener("click", () => enqueue(ids));
  }

  async function openGenre(genre) {
    const data = await api(`/api/genre/${encodeURIComponent(genre)}`);
    remember(data.tracks);
    const ids = data.tracks.map((t) => t.id);
    $("#view").innerHTML = `
      <div class="detail-head"><div class="detail-meta"><div class="kicker">Genre</div><h1>${esc(genre)}</h1>
      <div class="sub">${data.tracks.length} songs</div></div></div>
      <div class="detail-actions"><button class="primary-btn" id="play-genre">▶ Play</button></div>
      ${tracklistHtml(data.tracks, "genre")}`;
    bindTracks($("#view"));
    $("#play-genre").addEventListener("click", () => playList(ids, 0, "genre"));
  }

  async function openPlaylist(id) {
    const p = await api(`/api/playlist?id=${encodeURIComponent(id)}`);
    remember(p.tracks);
    const ids = p.tracks.map((t) => t.id);
    $("#view").innerHTML = `
      <div class="detail-head">
        <img src="${cover(id)}" alt="" />
        <div class="detail-meta"><div class="kicker">Playlist</div><h1>${esc(p.name)}</h1>
        <div class="sub">${p.tracks.length} songs${p.description ? " · " + esc(p.description) : ""}</div></div>
      </div>
      <div class="detail-actions"><button class="primary-btn" id="play-pl">▶ Play</button>
      <button class="ghost-btn" id="rename-pl">Rename</button>
      <button class="ghost-btn" id="delete-pl">Delete</button></div>
      ${p.tracks.length ? tracklistHtml(p.tracks, "playlist") : '<div class="empty">Empty playlist — add songs with the + button.</div>'}`;
    bindTracks($("#view"));
    $("#play-pl").addEventListener("click", () => playList(ids, 0, "playlist"));
    $("#rename-pl").addEventListener("click", async () => {
      const name = prompt("Playlist name", p.name);
      if (!name) return;
      await api("/api/playlist/rename", { method: "POST", body: { playlistId: id, name } });
      toast("Renamed"); openPlaylist(id); loadPlaylists();
    });
    $("#delete-pl").addEventListener("click", async () => {
      if (!confirm(`Delete “${p.name}”?`)) return;
      await api("/api/playlist/delete", { method: "POST", body: { playlistId: id } });
      toast("Playlist deleted"); go("library"); loadPlaylists();
    });
    // remove-on-click for playlist rows
    $$(".track", $("#view")).forEach((el) => {
      el.addEventListener("contextmenu", async (e) => {
        e.preventDefault();
        if (!confirm(`Remove “${el.querySelector(".tk-title").textContent}” from this playlist?`)) return;
        await api("/api/playlist/tracks", { method: "POST", body: { playlistId: id, action: "remove", trackId: el.dataset.id } });
        openPlaylist(id);
      });
    });
  }

  async function openTrack(id) {
    const t = state.tracks.get(id) || await api(`/api/track/${encodeURIComponent(id)}`).catch(() => null);
    if (!t) return toast("Track not found");
    remember([t]);
    playList([t.id], 0, "single");
    openAlbum(t.albumId).catch(() => {});
  }

  // Append to the live queue. The server keeps the canonical order so a phone
  // and a PC watching the same session stay in sync.
  async function enqueue(ids) {
    if (!state.queue.length) {
      if (ids.length) await playList(ids, 0, "queue");
      return;
    }
    state.queue = state.queue.concat(ids);
    try {
      const snap = await api("/api/queue", {
        method: "POST",
        body: { trackIds: state.queue, index: state.index, context: "queue" },
      });
      if (snap && Array.isArray(snap.tracks)) state.queue = snap.trackIds;
    } catch { /* local queue is still correct */ }
    toast(`${ids.length} song${ids.length > 1 ? "s" : ""} queued`);
    renderQueueDrawer();
  }

  /* ───────── playlists / auth plumbing ───────── */

  async function loadPlaylists() {
    if (!state.token) { state.playlists = []; renderLibraryNav(); return; }
    state.playlists = await api("/api/playlists").catch(() => []);
    renderLibraryNav();
  }

  function renderLibraryNav() {
    const el = $("#playlist-list");
    if (!el) return;
    if (!state.playlists.length) {
      el.innerHTML = `<div class="pl-item" style="cursor:default"><div class="pl-txt"><b>Liked Songs</b><small>Tap ♥ on a song</small></div></div>`;
      return;
    }
    el.innerHTML = state.playlists.map((p) => `
      <button class="pl-item" data-pl="${p.id}">
        <img src="${cover(p.id)}" alt="" />
        <div class="pl-txt"><b>${esc(p.name)}</b><small>${p.trackCount} songs</small></div>
      </button>`).join("");
    $$("[data-pl]", el).forEach((b) => b.addEventListener("click", () => openPlaylist(b.dataset.pl)));
  }

  async function newPlaylist() {
    if (!state.token) return openAuth();
    const name = prompt("Playlist name", "My Playlist");
    if (!name) return;
    const r = await api("/api/playlists", { method: "POST", body: { name } });
    await loadPlaylists();
    toast("Playlist created");
    openPlaylist(r.id);
  }

  function openAuth(mode = "login") {
    if (mode !== "login" && mode !== "signup") mode = "login"; // guard: never receive an Event
    const modal = $("#auth-modal");
    modal.hidden = false;
    setAuthMode(mode);
    setTimeout(() => $("input[name=email]").focus(), 60);
  }
  let authMode = "login";
  function setAuthMode(m) {
    authMode = m;
    $("#auth-title").textContent = m === "login" ? "Sign in to BANU" : "Create your account";
    $("#auth-sub").textContent = m === "login" ? "Your likes, playlists and history, synced everywhere." : "Free, instant, no email verification in this demo.";
    $("#name-field").hidden = m === "login";
    $("#auth-submit").textContent = m === "login" ? "Sign in" : "Create account";
    $("#auth-switch-text").textContent = m === "login" ? "New here?" : "Already have an account?";
    $("#auth-switch-btn").textContent = m === "login" ? "Create an account" : "Sign in";
    $("#auth-error").hidden = true;
  }

  $("#auth-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const fd = new FormData(e.target);
    const body = { email: fd.get("email"), password: fd.get("password"), name: fd.get("name") || "" };
    try {
      const r = await api(authMode === "login" ? "/api/auth/login" : "/api/auth/signup", { method: "POST", body });
      state.token = r.token;
      localStorage.setItem("banu.token", r.token);
      await loadMe();
      $("#auth-modal").hidden = true;
      toast(authMode === "login" ? "Welcome back" : "Account created");
      go(state.view);
    } catch (err) {
      const box = $("#auth-error");
      box.textContent = err.message;
      box.hidden = false;
    }
  });
  $("#auth-close").addEventListener("click", () => ($("#auth-modal").hidden = true));
  $("#auth-switch-btn").addEventListener("click", () => setAuthMode(authMode === "login" ? "signup" : "login"));
  $("#account-btn").addEventListener("click", () => (state.token ? signOut() : openAuth()));
  $("#avatar").addEventListener("click", () => (state.token ? signOut() : openAuth()));

  async function loadMe() {
    if (!state.token) { state.user = null; return; }
    try {
      state.user = await api("/api/auth/me");
      $("#avatar").textContent = (state.user.name || "B")[0].toUpperCase();
      $("#account-btn").textContent = state.user.name.split(" ")[0];
      $("#account-btn").title = "Sign out";
    } catch {
      state.token = ""; localStorage.removeItem("banu.token"); state.user = null;
    }
    loadPlaylists();
    await loadLikes();
  }

  async function loadLikes() {
    state.likes = new Set();
    if (!state.token) { paintLikes(); return; }
    const lib = await api("/api/me/library").catch(() => null);
    if (lib) lib.likedTracks.forEach((t) => state.likes.add(t.id));
    paintLikes();
  }

  function signOut() {
    state.token = ""; state.user = null; state.likes = new Set();
    localStorage.removeItem("banu.token");
    $("#account-btn").textContent = "Sign in";
    $("#avatar").textContent = "B";
    loadPlaylists(); paintLikes(); go("library");
    toast("Signed out");
  }

  async function importCsv() {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".csv,text/csv";
    input.onchange = async () => {
      const file = input.files[0];
      if (!file) return;
      const csv = await file.text();
      try {
        const r = await api("/api/me/import", { method: "POST", body: { csv } });
        toast(`Imported ${r.imported} songs (${r.matched} matched)`);
        go("library");
      } catch (e) { toast(e.message); }
    };
    input.click();
  }

  /* ───────── navigation ───────── */

  function go(view) {
    state.view = view;
    $$(".nav-item, .tab").forEach((b) => b.classList.toggle("active", b.dataset.view === view));
    $("#search-wrap").hidden = view !== "search";
    $("#clear-search").hidden = true;
    if (view !== "search") $("#search-input").value = "";
    if (view === "home") renderHome();
    else if (view === "search") renderSearch();
    else if (view === "library") renderLibrary();
    $("#scroller").scrollTop = 0;
    history.replaceState(null, "", view === "home" ? "/web/" : `/web/#${view}`);
  }

  $$(".nav-item, .tab").forEach((b) => b.addEventListener("click", () => go(b.dataset.view)));

  let searchTimer = null;
  $("#search-input").addEventListener("input", (e) => {
    const q = e.target.value;
    $("#clear-search").hidden = !q;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => runSearch(q), 90);
  });
  $("#clear-search").addEventListener("click", () => {
    $("#search-input").value = ""; $("#clear-search").hidden = true; renderSearch();
  });
  $("#new-playlist").addEventListener("click", newPlaylist);

  /* ───────── player controls ───────── */

  $("#btn-play").addEventListener("click", () => {
    if (!audio.src) {
      const first = state.trackOrder && state.trackOrder[0];
      if (first && state.tracks.get(first)) playList(state.trackOrder, 0, "list");
      return;
    }
    if (audio.paused) { audio.play().then(() => setPlaying(true)).catch(() => {}); }
    else { audio.pause(); setPlaying(false); }
  });
  $("#btn-next").addEventListener("click", () => next());
  $("#btn-prev").addEventListener("click", prev);
  $("#now-like").addEventListener("click", () => {
    const cur = state.queue[state.index];
    if (cur) toggleLike(cur);
  });
  $("#seek").addEventListener("click", (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    const p = (e.clientX - r.left) / r.width;
    if (audio.duration) audio.currentTime = p * audio.duration;
  });
  $("#vol").addEventListener("click", (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    const p = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    audio.volume = p;
    $("#vol-fill").style.width = `${p * 100}%`;
  });
  $("#vol-fill").style.width = "80%";
  audio.volume = 0.8;

  // Media Session: lock-screen / headset controls on phone, media keys on PC.
  if ("mediaSession" in navigator) {
    navigator.mediaSession.setActionHandler("play", () => audio.play());
    navigator.mediaSession.setActionHandler("pause", () => audio.pause());
    navigator.mediaSession.setActionHandler("nexttrack", () => next());
    navigator.mediaSession.setActionHandler("previoustrack", () => prev());
  }

  /* ───────── queue drawer ───────── */

  const openDrawer = () => { renderQueueDrawer(); $("#drawer").classList.add("open"); $("#drawer").setAttribute("aria-hidden", "false"); $("#scrim").hidden = false; };
  const closeDrawer = () => { $("#drawer").classList.remove("open"); $("#drawer").setAttribute("aria-hidden", "true"); $("#scrim").hidden = true; };
  $("#btn-queue").addEventListener("click", openDrawer);
  $("#queue-btn").addEventListener("click", openDrawer);
  $("#drawer-close").addEventListener("click", closeDrawer);
  $("#scrim").addEventListener("click", closeDrawer);

  document.addEventListener("keydown", (e) => {
    if (e.target.matches("input, textarea")) return;
    if (e.code === "Space") { e.preventDefault(); $("#btn-play").click(); }
    if (e.code === "ArrowRight" && e.shiftKey) next();
    if (e.code === "ArrowLeft" && e.shiftKey) prev();
    if (e.key === "/") { e.preventDefault(); go("search"); }
    if (e.key === "Escape") closeDrawer();
  });

  /* ───────── PWA ───────── */

  let deferredPrompt = null;
  window.addEventListener("beforeinstallprompt", (e) => {
    e.preventDefault();
    deferredPrompt = e;
    $("#install-btn").hidden = false;
  });
  $("#install-btn").addEventListener("click", async () => {
    if (!deferredPrompt) return;
    deferredPrompt.prompt();
    await deferredPrompt.userChoice;
    deferredPrompt = null;
    $("#install-btn").hidden = true;
  });
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/web/sw.js").catch(() => {});
  }

  /* ───────── boot ───────── */

  (async function boot() {
    const t0 = performance.now();
    // Warm the API and grab genre → demo-clip mapping in parallel.
    await Promise.all([loadMe(), demoMap().catch(() => ({}))]);
    const hash = location.hash.replace("#", "");
    go(["home", "search", "library"].includes(hash) ? hash : "home");
    fetch("/api/bootstrap").catch(() => {});
    console.info(`BANU boot ${Math.round(performance.now() - t0)} ms`);
  })();
})();

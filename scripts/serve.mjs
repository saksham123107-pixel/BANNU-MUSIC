#!/usr/bin/env node
/**
 * BANU MUSIC — preview server.
 *
 * The production engine is Rust (crates/). This Node server implements the
 * SAME routes over the SAME data/catalog.json so the app is usable in the
 * browser preview without a Rust toolchain. Keep the two in sync; the Rust
 * server is the source of truth for latency and behaviour.
 */
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const PORT = Number(process.env.PORT || 3000);
const HOST = process.env.HOST || "0.0.0.0";

const catalog = JSON.parse(fs.readFileSync(path.join(ROOT, "data/catalog.json"), "utf8"));
const genreDemo = JSON.parse(fs.readFileSync(path.join(ROOT, "data/genre_demo.json"), "utf8"));
const genreDemoByTrack = new Map(catalog.tracks.filter((t) => t.audio).map((t) => [t.id, t.audio]));

const tracksById = new Map(catalog.tracks.map((t) => [t.id, t]));
const albumsById = new Map(catalog.albums.map((a) => [a.id, a]));
const artistsById = new Map(catalog.artists.map((a) => [a.id, a]));

/* ───────── library (persisted) ───────── */
const LIB_PATH = path.join(ROOT, "data/library.json");
let lib = { users: [], playlists: [], plays: {}, userPlays: {} };
try { lib = JSON.parse(fs.readFileSync(LIB_PATH, "utf8")); } catch { /* fresh */ }
if (!lib.users) lib = { users: [], playlists: [], plays: {}, userPlays: {} };

let saveTimer = null;
function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    try { fs.writeFileSync(LIB_PATH, JSON.stringify(lib)); } catch (e) { console.error("save failed", e.message); }
  }, 150);
}

function hash(salt, password) {
  let h = crypto.createHash("sha256").update(salt + ":" + password).digest();
  for (let i = 0; i < 12000; i++) h = crypto.createHash("sha256").update(h).update(password).digest();
  return h.toString("hex");
}

if (!lib.users.find((u) => u.id === "u_demo")) {
  const salt = crypto.randomBytes(8).toString("hex");
  lib.users.push({
    id: "u_demo", email: "demo@banu.music", name: "Demo Listener",
    salt, hash: hash(salt, "banu"), created: new Date().toISOString(),
    demo: true, token: "demo-" + crypto.randomBytes(12).toString("hex"),
    likes: [], history: [], genres: {}, plays: 0,
  });
  save();
}
const demoUser = lib.users.find((u) => u.id === "u_demo");

const userByToken = (t) => (t ? lib.users.find((u) => u.token === t) : null);
const isLiked = (uid, tid) => {
  const u = lib.users.find((x) => x.id === uid);
  return !!(u && u.likes.includes(tid));
};
const playsFor = (uid, tid) =>
  uid ? lib.userPlays[`${uid}|${tid}`] || 0 : lib.plays[tid] || 0;

/* ───────── ranking / search ───────── */
const norm = (s) => String(s).toLowerCase().replace(/[^a-z0-9\u0900-\u097F]+/g, " ").trim();

const inverted = new Map();
for (const t of catalog.tracks) {
  const text = norm(`${t.title} ${t.artist} ${t.album} ${t.genre} ${t.language}`);
  for (const tok of new Set(text.split(" ").filter(Boolean))) {
    if (!inverted.has(tok)) inverted.set(tok, []);
    inverted.get(tok).push(t.id);
  }
}

function search(q, limit = 30) {
  const ql = norm(q);
  if (!ql) return { tracks: [], albums: [], artists: [], top: null };
  const toks = ql.split(" ").filter(Boolean);
  const scores = new Map();
  for (const tok of toks) {
    for (const [word, ids] of inverted) {
      if (word !== tok && !word.startsWith(tok)) continue;
      const exact = word === tok;
      for (const id of ids) {
        const t = tracksById.get(id);
        let s = 20 + Math.floor(t.popularity / 2) + (exact ? 40 : 0);
        const nt = norm(t.title), na = norm(t.artist), nal = norm(t.album);
        if (nt === ql) s += 400; else if (nt.startsWith(ql)) s += 180; else if (nt.includes(ql)) s += 90;
        if (na === ql) s += 260; else if (na.includes(ql)) s += 120;
        if (nal.includes(ql)) s += 50;
        if (norm(t.genre) === ql) s += 60;
        scores.set(id, (scores.get(id) || 0) + s);
      }
    }
  }
  const tracks = [...scores.entries()].sort((a, b) => b[1] - a[1]).slice(0, limit).map(([id]) => tracksById.get(id));
  const albums = catalog.albums.filter((a) => norm(a.title + " " + a.artist).includes(ql)).slice(0, 6);
  const artists = catalog.artists.filter((a) => norm(a.name).includes(ql)).slice(0, 6);
  return { tracks, albums, artists, top: tracks[0] || null };
}

const sortByPopularity = (list) => [...list].sort((a, b) => b.popularity - a.popularity);
const byGenre = (g) => sortByPopularity(catalog.tracks.filter((t) => norm(t.genre) === norm(g)));
const fnv = (s) => {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = (h * 0x01000193) >>> 0; }
  return h >>> 0;
};
const day = Math.floor(Date.now() / 86400000);

function mix(salt, n) {
  return [...catalog.tracks]
    .map((t) => [t, t.popularity * 2 + (fnv(`${t.id}${salt}${day}`) % 60)])
    .sort((a, b) => b[1] - a[1])
    .slice(0, n)
    .map(([t]) => t);
}

/* ───────── serialisers ───────── */
function trackJson(t, uid) {
  return {
    id: t.id, title: t.title, artistId: t.artistId, artist: t.artist,
    albumId: t.albumId, album: t.album, durationMs: t.durationMs,
    genre: t.genre, language: t.language, year: t.year, trackNo: t.trackNo,
    cover: `/api/cover/${t.id}`, audio: t.audio || null,
    explicit: t.explicit, popularity: t.popularity,
    liked: isLiked(uid, t.id), plays: playsFor(uid, t.id),
  };
}
const albumJson = (a) => ({
  id: a.id, title: a.title, artist: a.artist, artistId: a.artistId, year: a.year,
  cover: `/api/cover/${a.id}`, trackCount: a.trackIds.length, tracks: a.trackIds,
});
const artistJson = (a) => ({
  id: a.id, name: a.name, monthlyListeners: a.monthlyListeners,
  cover: `/api/cover/${a.id}`, genres: a.genres,
});
const row = (title, kind, list) => ({ title, kind, tracks: list });

function greeting() {
  const h = new Date().getUTCHours();
  if (h < 12) return "Good morning";
  if (h < 17) return "Good afternoon";
  if (h < 21) return "Good evening";
  return "Good night";
}

function playlistsFor(uid) {
  return lib.playlists.filter((p) => p.owner === uid).map((p) => ({
    id: p.id, name: p.name, description: p.description || "",
    trackCount: p.trackIds.length, created: p.created,
    cover: p.trackIds[0] ? `/api/cover/${p.trackIds[0]}` : `/api/cover/${p.id}`,
  }));
}

/* ───────── queue ───────── */
const queue = { trackIds: [], index: 0, playing: false, positionMs: 0, context: "queue", version: 0 };
const queueState = () => ({ ...queue });

/* ───────── http helpers ───────── */
const json = (res, status, data) => {
  const body = Buffer.from(JSON.stringify(data));
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": body.length,
    "Cache-Control": "no-store",
  });
  res.end(body);
};
const err = (res, status, message) => json(res, status, { error: message });

const MIME = {
  ".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8", ".webmanifest": "application/manifest+json",
  ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".ico": "image/x-icon",
  ".wav": "audio/wav", ".mp3": "audio/mpeg", ".ogg": "audio/ogg", ".woff2": "font/woff2",
};

function sendFile(req, res, filePath, cache = "no-cache") {
  let stat;
  try { stat = fs.statSync(filePath); } catch { return err(res, 404, "not found"); }
  // "/web/" and any directory URL resolve to its index.html.
  if (stat.isDirectory()) {
    filePath = path.join(filePath, "index.html");
    try { stat = fs.statSync(filePath); } catch { return err(res, 404, "not found"); }
  }
  if (!stat.isFile()) return err(res, 404, "not found");
  const type = MIME[path.extname(filePath).toLowerCase()] || "application/octet-stream";
  const range = req.headers.range;
  if (range && type.startsWith("audio/")) {
    const m = /bytes=(\d*)-(\d*)/.exec(range);
    if (m) {
      const size = stat.size;
      let start = m[1] ? Number(m[1]) : size - Number(m[2] || 0);
      let end = m[2] && m[1] ? Math.min(Number(m[2]), size - 1) : size - 1;
      if (start > end || start >= size) { res.writeHead(416); return res.end(); }
      res.writeHead(206, {
        "Content-Type": type, "Content-Length": end - start + 1,
        "Content-Range": `bytes ${start}-${end}/${size}`, "Accept-Ranges": "bytes",
        "Cache-Control": cache,
      });
      return fs.createReadStream(filePath, { start, end }).pipe(res);
    }
  }
  res.writeHead(200, { "Content-Type": type, "Content-Length": stat.size, "Accept-Ranges": "bytes", "Cache-Control": cache });
  if (req.method === "HEAD") return res.end();
  fs.createReadStream(filePath).pipe(res);
}

const coverSvg = (key) => {
  const t = tracksById.get(key), al = albumsById.get(key), ar = artistsById.get(key);
  const label = t?.title || al?.title || ar?.name || key.replace(/-/g, " ");
  const hue = fnv(key) % 360;
  const initials = label.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("").toUpperCase();
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue},78%,52%)"/><stop offset="1" stop-color="hsl(${(hue + 48) % 360},72%,28%)"/></linearGradient>
<radialGradient id="r" cx="0.28" cy="0.2" r="0.85"><stop offset="0" stop-color="#fff" stop-opacity="0.26"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient></defs>
<rect width="512" height="512" fill="url(#g)"/><rect width="512" height="512" fill="url(#r)"/>
<circle cx="256" cy="256" r="150" fill="none" stroke="#fff" stroke-opacity="0.16" stroke-width="2"/>
<circle cx="256" cy="256" r="96" fill="none" stroke="#fff" stroke-opacity="0.12" stroke-width="2"/>
<text x="256" y="256" text-anchor="middle" dominant-baseline="central" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="150" font-weight="800" fill="#fff" fill-opacity="0.94" letter-spacing="-4">${initials.replace(/[<>&]/g, "")}</text></svg>`;
};

function readBody(req) {
  return new Promise((resolve) => {
    let raw = "";
    req.on("data", (c) => { raw += c; if (raw.length > 8e6) req.destroy(); });
    req.on("end", () => {
      try { resolve(raw ? JSON.parse(raw) : {}); } catch { resolve({}); }
    });
  });
}

/* ───────── routes ───────── */
const server = http.createServer(async (req, res) => {
  const started = process.hrtime.bigint();
  res.on("finish", () => {
    const us = Number(process.hrtime.bigint() - started) / 1000;
    res.__us = us;
  });
  const url = new URL(req.url, `http://${req.headers.host || "localhost"}`);
  const p = decodeURIComponent(url.pathname);
  const token = (req.headers.authorization || "").replace(/^Bearer /i, "") || url.searchParams.get("auth") || "";
  const user = userByToken(token);
  const uid = user?.id || null;

  try {
    /* static */
    if (p === "/" || p === "/web") { res.writeHead(302, { Location: "/web/" }); return res.end(); }
    if (p.startsWith("/media/") || p.startsWith("/web/")) {
      const rel = p.replace(/^\/+/, "").replace(/\.\./g, "");
      const file = path.join(ROOT, rel);
      const cache = p.startsWith("/media/") ? "public, max-age=86400" : "no-cache";
      return sendFile(req, res, file, cache);
    }
    if (p.startsWith("/api/cover/")) {
      const key = p.slice("/api/cover/".length).split("/")[0];
      const buf = Buffer.from(coverSvg(key));
      res.writeHead(200, { "Content-Type": "image/svg+xml", "Content-Length": buf.length, "Cache-Control": "public, max-age=604800" });
      return res.end(buf);
    }

    /* meta */
    if (p === "/api/health") return json(res, 200, { ok: true, service: "banu-music", runtime: "node-preview", version: "0.1.0" });
    if (p === "/api/stats") {
      const us = Math.round(Number(process.hrtime.bigint() - started) / 1000);
      return json(res, 200, { requests: 1, avgUs: us, tracks: catalog.tracks.length, albums: catalog.albums.length, artists: catalog.artists.length });
    }
    if (p === "/api/bootstrap") {
      return json(res, 200, {
        user: { name: user?.name || "Guest" },
        genres: catalog.genresList || groupBy("genre"),
        languages: groupBy("language"),
        demoToken: demoUser.token,
      });
    }

    /* browse */
    if (p === "/api/home") {
      return json(res, 200, {
        greeting: greeting(),
        rows: [
          row("Made for you", "made", catalog.tracks.slice().sort((a, b) => b.popularity - a.popularity).slice(0, 12).map((t) => trackJson(t, uid))),
          row("Trending now", "trending", mix(7, 12).map((t) => trackJson(t, uid))),
          row("Bollywood hits", "genre", byGenre("Bollywood").slice(0, 12).map((t) => trackJson(t, uid))),
          row("Punjabi pop", "genre", byGenre("Punjabi Pop").slice(0, 12).map((t) => trackJson(t, uid))),
          row("Lo-Fi study", "genre", byGenre("Lo-Fi").slice(0, 12).map((t) => trackJson(t, uid))),
          row("EDM drops", "genre", byGenre("EDM").slice(0, 12).map((t) => trackJson(t, uid))),
          row("Tamil melodies", "genre", byGenre("Tamil Melody").slice(0, 12).map((t) => trackJson(t, uid))),
          row("Late night R&B", "genre", byGenre("R&B").slice(0, 12).map((t) => trackJson(t, uid))),
        ],
        albums: catalog.albums.slice(0, 16).map(albumJson),
        artists: [...catalog.artists].sort((a, b) => b.monthlyListeners - a.monthlyListeners).slice(0, 16).map(artistJson),
        generatedAt: Date.now(),
      });
    }
    if (p === "/api/browse") {
      return json(res, 200, {
        genres: groupBy("genre").map((g) => ({ ...g, cover: `/api/cover/genre-${fnv(g.name)}` })),
        languages: groupBy("language"),
      });
    }
    if (p === "/api/search") {
      const q = url.searchParams.get("q") || "";
      const limit = Math.min(100, Number(url.searchParams.get("limit") || 30));
      const r = search(q, limit);
      const genreHit = groupBy("genre").some((g) => g.name.toLowerCase() === q.trim().toLowerCase());
      return json(res, 200, {
        query: q,
        tracks: r.tracks.map((t) => trackJson(t, uid)),
        albums: r.albums.map(albumJson),
        artists: r.artists.map(artistJson),
        top: r.top ? trackJson(r.top, uid) : null,
        genre: genreHit,
      });
    }
    if (p === "/api/tracks") {
      let list = catalog.tracks;
      if (url.searchParams.get("genre")) list = byGenre(url.searchParams.get("genre"));
      else if (url.searchParams.get("language")) list = sortByPopularity(catalog.tracks.filter((t) => norm(t.language) === norm(url.searchParams.get("language"))));
      else list = sortByPopularity(catalog.tracks);
      return json(res, 200, { tracks: list.slice(0, 500).map((t) => trackJson(t, uid)) });
    }
    if (p.startsWith("/api/genre/")) {
      const g = p.slice("/api/genre/".length);
      return json(res, 200, row(g, "genre", byGenre(g).map((t) => trackJson(t, uid))));
    }
    if (p.startsWith("/api/track/")) {
      const t = tracksById.get(p.slice("/api/track/".length));
      return t ? json(res, 200, trackJson(t, uid)) : err(res, 404, "track not found");
    }
    if (p.startsWith("/api/album/")) {
      const a = albumsById.get(p.slice("/api/album/".length));
      if (!a) return err(res, 404, "album not found");
      return json(res, 200, { album: albumJson(a), tracks: a.trackIds.map((id) => tracksById.get(id)).filter(Boolean).map((t) => trackJson(t, uid)) });
    }
    if (p.startsWith("/api/artist/")) {
      const a = artistsById.get(p.slice("/api/artist/".length));
      if (!a) return err(res, 404, "artist not found");
      const top = sortByPopularity(catalog.tracks.filter((t) => t.artistId === a.id));
      return json(res, 200, {
        artist: artistJson(a),
        topTracks: top.slice(0, 10).map((t) => trackJson(t, uid)),
        albums: catalog.albums.filter((al) => al.artistId === a.id).map(albumJson),
      });
    }

    /* auth */
    if (p === "/api/auth/signup" && req.method === "POST") {
      const b = await readBody(req);
      const email = String(b.email || "").trim().toLowerCase();
      const password = String(b.password || "");
      if (!email.includes("@") || email.length < 5) return err(res, 400, "enter a valid email address");
      if (password.length < 4) return err(res, 400, "password must be at least 4 characters");
      if (lib.users.some((u) => u.email === email)) return err(res, 400, "an account with this email already exists");
      const salt = crypto.randomBytes(8).toString("hex");
      const u = {
        id: "u" + Date.now().toString(36) + Math.random().toString(36).slice(2, 6),
        email, name: String(b.name || "").trim() || "Listener",
        salt, hash: hash(salt, password), created: new Date().toISOString(),
        demo: false, token: crypto.randomBytes(24).toString("hex"),
        likes: [], history: [], genres: {}, plays: 0,
      };
      lib.users.push(u); save();
      return json(res, 200, { token: u.token });
    }
    if (p === "/api/auth/login" && req.method === "POST") {
      const b = await readBody(req);
      const email = String(b.email || "").trim().toLowerCase();
      const u = lib.users.find((x) => x.email === email);
      if (!u) return err(res, 401, "no account with that email");
      if (hash(u.salt, String(b.password || "")) !== u.hash) return err(res, 401, "wrong password");
      return json(res, 200, { token: u.token });
    }
    if (p === "/api/auth/me") {
      if (!user) return err(res, 401, "not signed in");
      return json(res, 200, { id: user.id, email: user.email, name: user.name, demo: user.demo, token: user.token });
    }

    /* library */
    if (p === "/api/me/library") {
      if (!uid) return err(res, 401, "sign in to see your library");
      const u = lib.users.find((x) => x.id === uid);
      return json(res, 200, {
        likedTracks: u.likes.map((id) => tracksById.get(id)).filter(Boolean).map((t) => trackJson(t, uid)),
        playlists: playlistsFor(uid),
        topGenres: Object.entries(u.genres || {}).sort((a, b) => b[1] - a[1]).slice(0, 6).map(([name, plays]) => ({ name, plays })),
      });
    }
    if (p === "/api/me/recent") {
      if (!uid) return json(res, 200, { tracks: [] });
      const u = lib.users.find((x) => x.id === uid);
      const seen = new Set();
      const list = [];
      for (const h of u.history || []) {
        if (seen.has(h.trackId)) continue;
        seen.add(h.trackId);
        const t = tracksById.get(h.trackId);
        if (t) list.push(t);
        if (list.length >= 12) break;
      }
      return json(res, 200, { tracks: list.map((t) => trackJson(t, uid)) });
    }
    if (p === "/api/me/play" && req.method === "POST") {
      const b = await readBody(req);
      const t = tracksById.get(b.trackId);
      if (!t) return err(res, 404, "track not found");
      lib.plays[t.id] = (lib.plays[t.id] || 0) + 1;
      if (uid) {
        const u = lib.users.find((x) => x.id === uid);
        u.plays = (u.plays || 0) + 1;
        u.genres = u.genres || {};
        u.genres[t.genre] = (u.genres[t.genre] || 0) + 1;
        u.history = u.history || [];
        u.history.unshift({ trackId: t.id, at: new Date().toISOString(), ms: b.ms || 0 });
        u.history = u.history.slice(0, 200);
        lib.userPlays[`${uid}|${t.id}`] = (lib.userPlays[`${uid}|${t.id}`] || 0) + 1;
      }
      save();
      return json(res, 200, { ok: true, plays: playsFor(uid, t.id) });
    }
    if (p.startsWith("/api/like/")) {
      if (!uid) return err(res, 401, "sign in to like songs");
      const id = p.slice("/api/like/".length);
      if (!tracksById.has(id)) return err(res, 404, "track not found");
      const b = await readBody(req);
      const u = lib.users.find((x) => x.id === uid);
      const liked = typeof b.liked === "boolean" ? b.liked : req.method !== "DELETE";
      u.likes = u.likes.filter((x) => x !== id);
      if (liked) u.likes.unshift(id);
      save();
      return json(res, 200, { trackId: id, liked });
    }

    /* queue */
    if (p === "/api/queue") {
      if (req.method === "POST") {
        const b = await readBody(req);
        queue.trackIds = Array.isArray(b.trackIds) ? b.trackIds.filter((id) => tracksById.has(id)) : queue.trackIds;
        queue.index = Math.min(Number(b.index ?? queue.index) || 0, Math.max(0, queue.trackIds.length - 1));
        queue.playing = true;
        queue.positionMs = 0;
        queue.context = b.context || "queue";
        queue.version++;
      }
      return json(res, 200, { ...queueState(), tracks: queue.trackIds.map((id) => trackJson(tracksById.get(id), uid)) });
    }
    if (p === "/api/queue/next" || p === "/api/queue/prev") {
      if (queue.trackIds.length) {
        queue.index = p.endsWith("next")
          ? (queue.index + 1) % queue.trackIds.length
          : (queue.index - 1 + queue.trackIds.length) % queue.trackIds.length;
        queue.playing = true; queue.positionMs = 0; queue.version++;
      }
      return json(res, 200, { ...queueState(), tracks: queue.trackIds.map((id) => trackJson(tracksById.get(id), uid)) });
    }
    if (p === "/api/queue/play") {
      const b = await readBody(req);
      if (typeof b.playing === "boolean") queue.playing = b.playing;
      if (typeof b.positionMs === "number") queue.positionMs = b.positionMs;
      if (typeof b.index === "number" && queue.trackIds.length) {
        queue.index = Math.min(b.index, queue.trackIds.length - 1); queue.positionMs = 0;
      }
      queue.version++;
      return json(res, 200, queueState());
    }

    /* playlists */
    if (p === "/api/playlists") {
      if (!uid) return json(res, 200, []);
      if (req.method === "POST") {
        const b = await readBody(req);
        const pl = {
          id: "pl" + Date.now().toString(36) + Math.random().toString(36).slice(2, 5),
          owner: uid, name: String(b.name || "My Playlist").trim() || "My Playlist",
          description: String(b.description || ""), trackIds: [],
          created: new Date().toISOString(),
        };
        lib.playlists.push(pl); save();
        return json(res, 200, { id: pl.id, name: pl.name });
      }
      return json(res, 200, playlistsFor(uid));
    }
    if (p === "/api/playlist") {
      const pl = lib.playlists.find((x) => x.id === url.searchParams.get("id"));
      if (!pl) return err(res, 404, "playlist not found");
      return json(res, 200, {
        id: pl.id, name: pl.name, description: pl.description, created: pl.created, owner: pl.owner,
        tracks: pl.trackIds.map((id) => tracksById.get(id)).filter(Boolean).map((t) => trackJson(t, uid)),
      });
    }
    if (p === "/api/playlist/tracks" && req.method === "POST") {
      if (!uid) return err(res, 401, "sign in first");
      const b = await readBody(req);
      const pl = lib.playlists.find((x) => x.id === b.playlistId);
      if (!pl) return err(res, 404, "playlist not found");
      if (pl.owner !== uid) return err(res, 403, "not your playlist");
      if (b.action === "add") { if (!pl.trackIds.includes(b.trackId)) pl.trackIds.push(b.trackId); }
      else {
        if (typeof b.index === "number") pl.trackIds.splice(b.index, 1);
        else pl.trackIds = pl.trackIds.filter((x) => x !== b.trackId);
      }
      save();
      return json(res, 200, {
        id: pl.id, name: pl.name, description: pl.description, created: pl.created, owner: pl.owner,
        tracks: pl.trackIds.map((id) => tracksById.get(id)).filter(Boolean).map((t) => trackJson(t, uid)),
      });
    }
    if (p === "/api/playlist/rename" && req.method === "POST") {
      const b = await readBody(req);
      const pl = lib.playlists.find((x) => x.id === b.playlistId);
      if (!pl) return err(res, 404, "playlist not found");
      if (pl.owner !== uid) return err(res, 403, "not your playlist");
      if (b.name) pl.name = String(b.name).trim();
      if (typeof b.description === "string") pl.description = b.description;
      save();
      return json(res, 200, { ok: true });
    }
    if (p === "/api/playlist/delete" && req.method === "POST") {
      const b = await readBody(req);
      const i = lib.playlists.findIndex((x) => x.id === b.playlistId && x.owner === uid);
      if (i < 0) return err(res, 404, "playlist not found");
      lib.playlists.splice(i, 1); save();
      return json(res, 200, { ok: true });
    }
    if (p === "/api/me/import" && req.method === "POST") {
      if (!uid) return err(res, 401, "sign in to import");
      const b = await readBody(req);
      const u = lib.users.find((x) => x.id === uid);
      const ids = [];
      for (const id of b.trackIds || []) if (tracksById.has(id)) ids.push(id);
      if (typeof b.csv === "string") {
        for (const line of b.csv.split(/\r?\n/).slice(1)) {
          const clean = splitCsv(line);
          if (clean.length < 2) continue;
          // Spotify exports "Track Name, Artist Name, Album Name, ..." but some
          // tools prepend a row number, so try both layouts.
          let hit = null;
          for (const [tc, ac] of [[0, 1], [1, 2]]) {
            if (clean.length <= Math.max(tc, ac)) continue;
            const title = norm(clean[tc]);
            const artist = norm(clean[ac]);
            hit = catalog.tracks.find((t) => norm(t.title) === title && norm(t.artist) === artist)
              || catalog.tracks.find((t) => norm(t.title) === title);
            if (hit) break;
          }
          if (hit) ids.push(hit.id);
        }
      }
      let imported = 0, skipped = 0;
      for (const id of ids) { if (u.likes.includes(id)) skipped++; else { u.likes.push(id); imported++; } }
      save();
      return json(res, 200, { imported, skipped, matched: ids.length });
    }

    return err(res, 404, "no such endpoint");
  } catch (e) {
    console.error(e);
    return err(res, 500, "server error");
  }
});

/** RFC-4180-ish single-line CSV splitter (mirrors split_csv in the Rust API). */
function splitCsv(line) {
  const out = [];
  let cur = "";
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (c === '"') {
      if (quoted && line[i + 1] === '"') { cur += '"'; i++; }
      else quoted = !quoted;
    } else if (c === "," && !quoted) {
      out.push(cur); cur = "";
    } else cur += c;
  }
  out.push(cur);
  return out;
}

function groupBy(field) {
  const m = new Map();
  for (const t of catalog.tracks) m.set(t[field], (m.get(t[field]) || 0) + 1);
  return [...m.entries()].sort((a, b) => b[1] - a[1]).map(([name, count]) => ({ name, count }));
}

server.listen(PORT, HOST, () => {
  console.log(`BANU MUSIC preview  http://${HOST}:${PORT}/web/`);
  console.log(`catalog: ${catalog.tracks.length} tracks · ${catalog.albums.length} albums · ${catalog.artists.length} artists`);
});

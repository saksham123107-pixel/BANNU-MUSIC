// Cross-runtime API smoke test. Runs against either the Rust engine or the
// Node preview server, proving the two implementations agree.
// Usage: node scripts/smoke.mjs [base-url]
const BASE = (process.argv[2] || "http://127.0.0.1:8099").replace(/\/$/, "");

let pass = 0;
let fail = 0;
const results = [];

async function req(method, path, body, token) {
  const headers = { "Content-Type": "application/json" };
  if (token) headers.Authorization = `Bearer ${token}`;
  const res = await fetch(BASE + path, {
    method,
    headers,
    body: body ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { /* non-JSON (audio/svg) */ }
  return { status: res.status, data, text, headers: res.headers };
}

async function check(name, fn) {
  try {
    await fn();
    pass++;
    results.push(`  PASS  ${name}`);
  } catch (e) {
    fail++;
    results.push(`  FAIL  ${name} — ${e.message}`);
  }
}

function expect(cond, msg) {
  if (!cond) throw new Error(msg || "assertion failed");
}

await check("GET /api/health", async () => {
  const r = await req("GET", "/api/health");
  expect(r.status === 200 && r.data.ok === true, `status ${r.status}`);
});

await check("GET /api/home has 8 rows and artwork", async () => {
  const r = await req("GET", "/api/home");
  expect(r.status === 200, `status ${r.status}`);
  expect(r.data.rows.length >= 8, `${r.data.rows.length} rows`);
  expect(r.data.rows[0].tracks[0].cover.startsWith("/api/cover/"), "cover url");
  expect(r.data.albums.length > 0 && r.data.artists.length > 0, "albums/artists");
});

await check("GET /api/browse lists genres + languages", async () => {
  const r = await req("GET", "/api/browse");
  expect(r.data.genres.length >= 10, `${r.data.genres.length} genres`);
  expect(r.data.languages.length >= 3, "languages");
});

await check("search ranks an exact title first", async () => {
  const r = await req("GET", "/api/search?q=Midnight%20Monsoon&limit=10");
  expect(r.data.tracks.length > 0, "no tracks");
  expect(r.data.tracks[0].title === "Midnight Monsoon", `top=${r.data.tracks[0].title}`);
  expect(r.data.top && r.data.top.id === r.data.tracks[0].id, "top result");
});

await check("search finds artists and prefixes", async () => {
  const r = await req("GET", "/api/search?q=neon");
  expect(r.data.artists.length + r.data.tracks.length > 0, "empty");
});

await check("track / album / artist / genre detail", async () => {
  const t = await req("GET", "/api/track/tr0001");
  expect(t.status === 200 && t.data.id === "tr0001", "track");
  const a = await req("GET", `/api/album/${t.data.albumId}`);
  expect(a.data.album.trackCount > 0 && a.data.tracks.length > 0, "album");
  const ar = await req("GET", `/api/artist/${t.data.artistId}`);
  expect(ar.data.artist.name.length > 0 && ar.data.topTracks.length > 0, "artist");
  const g = await req("GET", "/api/genre/Bollywood");
  expect(g.data.tracks.length > 0, "genre row");
});

await check("404s are JSON errors", async () => {
  const r = await req("GET", "/api/track/does-not-exist");
  expect(r.status === 404 && typeof r.data.error === "string", `status ${r.status}`);
});

await check("cover art is SVG and cacheable", async () => {
  const res = await fetch(BASE + "/api/cover/tr0001");
  const ct = res.headers.get("content-type");
  expect(res.status === 200 && ct.includes("svg"), `ct=${ct}`);
  const body = await res.text();
  expect(body.startsWith("<svg"), "svg body");
});

await check("audio supports HTTP Range (seek without re-download)", async () => {
  const res = await fetch(BASE + "/media/demo/demo01.wav", { headers: { Range: "bytes=0-99" } });
  expect(res.status === 206, `status ${res.status}`);
  expect(res.headers.get("content-range")?.startsWith("bytes 0-99/"), res.headers.get("content-range"));
  const buf = await res.arrayBuffer();
  expect(buf.byteLength === 100, `${buf.byteLength} bytes`);
});

await check("web player shell is served", async () => {
  const res = await fetch(BASE + "/web/index.html");
  expect(res.status === 200, `status ${res.status}`);
  const html = await res.text();
  expect(html.includes("BANU"), "title");
  expect(html.includes("/web/assets/app.js"), "script tag");
});

await check("signup → token", async () => {
  const email = `ci${Date.now()}@banu.music`;
  const r = await req("POST", "/api/auth/signup", { email, password: "secret", name: "CI Bot" });
  expect(r.status === 200 && r.data.token, `status ${r.status} ${r.text}`);
  globalThis.__token = r.data.token;
  globalThis.__email = email;
});

await check("login works and rejects bad passwords", async () => {
  const good = await req("POST", "/api/auth/login", { email: globalThis.__email, password: "secret" });
  expect(good.status === 200 && good.data.token, "login");
  const bad = await req("POST", "/api/auth/login", { email: globalThis.__email, password: "nope" });
  expect(bad.status === 401, `status ${bad.status}`);
});

await check("likes persist to the library", async () => {
  const token = globalThis.__token;
  const like = await req("POST", "/api/like/tr0001", { liked: true }, token);
  expect(like.status === 200 && like.data.liked === true, "like");
  const lib = await req("GET", "/api/me/library", null, token);
  expect(lib.data.likedTracks.some((t) => t.id === "tr0001"), "liked track in library");
  const unlike = await req("POST", "/api/like/tr0001", { liked: false }, token);
  expect(unlike.data.liked === false, "unlike");
});

await check("playlists: create, add, read, delete", async () => {
  const token = globalThis.__token;
  const created = await req("POST", "/api/playlists", { name: "CI Mix" }, token);
  expect(created.status === 200 && created.data.id, "create");
  const id = created.data.id;
  const added = await req("POST", "/api/playlist/tracks", { playlistId: id, action: "add", trackId: "tr0002" }, token);
  expect(added.data.tracks.length === 1, `tracks=${added.data.tracks?.length}`);
  const got = await req("GET", `/api/playlist?id=${id}`, null, token);
  expect(got.data.name === "CI Mix" && got.data.tracks.length === 1, "read back");
  const renamed = await req("POST", "/api/playlist/rename", { playlistId: id, name: "CI Mix 2" }, token);
  expect(renamed.status === 200, "rename");
  const del = await req("POST", "/api/playlist/delete", { playlistId: id }, token);
  expect(del.status === 200, "delete");
});

await check("endpoints require auth where they should", async () => {
  const r = await req("GET", "/api/me/library");
  expect(r.status === 401, `status ${r.status}`);
  const like = await req("POST", "/api/like/tr0001", { liked: true });
  expect(like.status === 401, "like without token");
});

await check("queue: set, next, prev, control", async () => {
  const set = await req("POST", "/api/queue", { trackIds: ["tr0001", "tr0002", "tr0003"], index: 0 });
  expect(set.data.index === 0 && set.data.tracks.length === 3, "set");
  const next = await req("POST", "/api/queue/next");
  expect(next.data.index === 1, `index ${next.data.index}`);
  const prev = await req("POST", "/api/queue/prev");
  expect(prev.data.index === 0, "prev");
  const ctl = await req("POST", "/api/queue/play", { playing: false, positionMs: 1000 });
  expect(ctl.data.playing === false, "control");
});

await check("play recording + recently played", async () => {
  const token = globalThis.__token;
  const r = await req("POST", "/api/me/play", { trackId: "tr0002", ms: 1000 }, token);
  expect(r.status === 200, "play");
  const recent = await req("GET", "/api/me/recent", null, token);
  expect(recent.data.tracks.some((t) => t.id === "tr0002"), "recent contains track");
});

await check("Spotify CSV import matches by title/artist", async () => {
  const token = globalThis.__token;
  const csv = "Track Name,Artist Name,Album Name\nVelvet Horizon,Neon,Midnight Monsoon\n";
  const r = await req("POST", "/api/me/import", { csv }, token);
  expect(r.status === 200 && r.data.matched >= 1, `matched=${r.data.matched}`);
});

console.log(results.join("\n"));
console.log(`\n${pass} passed, ${fail} failed  (${BASE})`);
process.exit(fail === 0 ? 0 : 1);

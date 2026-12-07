# BANU MUSIC

**Every genre. Every mood. Almost no latency.**
A music player for **phone and PC** with a zero-dependency **Rust** engine.

```
BANU MUSIC  ·  Rust engine
  catalog   303 tracks · 64 albums · 48 artists · 12 genres · 8 languages
  boot      ~2 ms        search   < 0.1 ms       home screen  < 2 ms
```

---

## Run it in 30 seconds

```bash
# Option 1 — the real thing (Rust, no dependencies, builds offline)
cargo run --release -p banu-server -- --port 8080
open http://127.0.0.1:8080/web/          # Windows: start ...

# Option 2 — browser preview without a Rust toolchain (same API, same UI)
npm start                                # → http://127.0.0.1:3000/web/
```

<p align="center"><em>Home › Search › Library › Queue › Now playing — one responsive UI for phone and PC.</em></p>

---

## What you get

| | |
|---|---|
| **Browse** | Daily-mixed rows ("Made for you", "Trending now"), 12 genre rows, albums, artists |
| **Search** | Instant prefix search over title/artist/album/genre/language with ranked top result |
| **Player** | Gapless-ish queue, seek, volume, next/prev, media keys, lock-screen metadata, **HTTP Range** seeking |
| **Library** | Liked songs, playlists (create/rename/delete/add/remove), recently played, top genres |
| **Import** | Bring a Spotify "Liked Songs" CSV across — matched by title + artist |
| **Accounts** | Email + password (SHA-256, 12k rounds, per-user salt), bearer tokens |
| **Multi-device** | One shared queue: hit next on your phone, the PC skips too |
| **Artwork** | Generated SVG covers — instant, cacheable, zero assets to ship |
| **Installable** | PWA + service worker (works offline); Tauri desktop; Kotlin/Android app |

## Platform strategy — different language per platform, one engine

You asked whether PC and phone should be written in different languages. **They
are** — but the part that has to be fast is shared:

| platform | shell | language | why |
|---|---|---|---|
| **PC** | Tauri window (`desktop/`) | **Rust** | native WebView, ~10 MB binary, hardware decode |
| **Phone** | `android/` | **Kotlin** + Compose + Media3/ExoPlayer | first-class lock-screen/Bluetooth/AAudio playback |
| **Both** | `web/` PWA | vanilla JS (~30 KB) | one UI, installs anywhere, works offline |
| **All of them** | `crates/` | **Rust**, zero deps | search, catalog, queue, library, streaming — single source of truth |

No logic is duplicated: every shell talks to the same JSON API, so a fix in the
engine lands on all three platforms at once.

## Repository layout

```
crates/
  banu-core/        zero-dependency engine: catalog, search, library, queue,
                    HTTP/1.1 server, JSON, SHA-256            (no external crates)
  banu-server-app/  the API surface (routing + JSON rendering)
  banu-server/      the `banu-server` binary
web/                the player UI (index.html, assets/, sw.js, manifest)
desktop/            Rust + Tauri PC shell
android/            Kotlin + Media3 phone app
scripts/
  serve.mjs         Node mirror of the API (browser preview + CI)
  smoke.mjs         contract test that runs against Rust *or* Node
  gen_catalog.py    regenerate data/catalog.json
  gen_audio.py      regenerate the demo audio loops
data/catalog.json   the catalog (single source of truth)
media/demo/*.wav    generated instrumental loops
docs/               architecture.md · catalog.md · android.md · native-window.md
```

## Latency, measured not promised

The engine has no async runtime, no TLS stack and no database on the hot path:
the catalog is built once at boot and every response is pre-rendered JSON.

* `GET /api/home` returns 8 rows + 16 albums + 16 artists from memory.
* Search uses an inverted index (`HashMap<token, Vec<track>>`) with prefix
  expansion — a two-letter query touches a few posting lists, not 303 rows.
* Connections are keep-alive with `TCP_NODELAY`; audio supports `Range:` so
  seeking never re-downloads.
* The header pill shows the live round trip of your last request;
  `GET /api/stats` returns p50/p95/p99 for the running process.

```bash
curl -s localhost:8080/api/stats
{"requests":128,"avgUs":41,"p50Us":33,"p95Us":91,"p99Us":180,"maxUs":3010,...}
```

## Tests

```bash
cargo test --workspace              # unit tests: SHA-256 vectors, JSON parser, ranges
node scripts/smoke.mjs              # 18 API contract checks (Rust or Node)
node web/tests/uitest.mjs           # 16 UI checks in jsdom (needs --start server)
```

CI (`.github/workflows/ci.yml`) compiles and tests on **Linux, macOS and
Windows**, then boots the Rust server and runs the same API contract plus the
jsdom UI suite. `.github/workflows/release.yml` publishes signed-per-platform
archives on `v*` tags.

## About the catalogue

This repo ships a **generated** demo catalogue (fictional artists, original
generated audio loops) — it is published, not pirated. Spotify's catalogue is
DRM-licensed and cannot legally be bundled; `docs/catalog.md` shows how to point
BANU at files you own, Jamendo/FMA (Creative Commons) or a commercial DSP deal,
plus the one-command import of a user's own Spotify *liked songs*.

## Roadmap

- [ ] WASM build of `banu-core` so the browser can search the catalog offline
- [ ] Opus (`.ogg`) transcoding pipeline for smaller streams
- [ ] Gapless playback with a preload buffer of the next track
- [ ] Lyrics (`.lrc`) with time-synced scrolling
- [ ] Collaborative playlists (the queue is already server-authoritative)
- [ ] Android Auto / CarPlay browse trees

## License

MIT for the code. The demo catalog and audio are generated and covered by the
same license.

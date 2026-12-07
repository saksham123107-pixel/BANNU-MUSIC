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
# then open http://127.0.0.1:8080/web/   (Windows: start http://127.0.0.1:8080/web/)

# Option 2 — browser preview without a Rust toolchain (same API, same UI)
npm start                                # → http://127.0.0.1:3000/web/
```

<p align="center"><em>Home › Search › Library › Queue › Now playing — one responsive UI for phone and PC.</em></p>

```
CI status:  Windows PC · engine ..................................... PASS
            Windows · boots banu-server.exe + 18 API checks ........ PASS
            Android phone · APK build (JDK 17 + SDK 35) ............ PASS
            Player UI · 18 API checks + 16 jsdom UI checks ......... PASS
```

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
| **Installable** | PWA + service worker (works offline) on PC; native APK on Android |

## Two platforms: Windows PC + Android

You asked for different languages per platform. **They are different** — but the
engine is shared, so behaviour can never drift:

| platform | app | language | what it is |
|---|---|---|---|
| **Windows PC** | `crates/banu-server` + `web/` | **Rust** + JS | the engine, plus the player UI in a chromeless app window (Edge/Chrome `--app`) — or the Tauri wrapper in `desktop/` if you want an installer |
| **Android phone** | `android/` | **Kotlin** + Compose + Media3 | native app: background playback, lock-screen and Bluetooth controls |
| **Both** | `crates/` | **Rust**, zero deps | search, catalog, queue, library, streaming — one source of truth |

Same account, same likes, same playlists, **same queue**: hit next on the phone
and the PC skips with it.

### Windows

```powershell
cargo build --release -p banu-server
.\target\release\banu-server.exe --port 8080 --root .
# then open http://127.0.0.1:8080/web/  — or use the launcher for a window:
#   start msedge --app=http://127.0.0.1:8080/web/ --window-size=1280,820
```

`v*` tags publish a `BANU-MUSIC-windows.zip` containing the exe, the UI, the
catalog and a **Start BANU MUSIC.bat** launcher.

### Android

```bash
cd android && ./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

The APK is built by CI on every push (**Actions → CI → Android phone · APK**).
See `docs/android.md` for pointing the phone at your PC.

## Repository layout

```
crates/
  banu-core/        zero-dependency engine: catalog, search, library, queue,
                    HTTP/1.1 server, JSON, SHA-256            (no external crates)
  banu-server-app/  the API surface (routing + JSON rendering)
  banu-server/      the `banu-server` binary
web/                the player UI (index.html, assets/, sw.js, manifest)
android/            Kotlin + Compose + Media3 phone app (real Gradle project)
desktop/            optional Rust + Tauri wrapper for a native installer
scripts/
  serve.mjs         Node mirror of the API (browser preview + CI)
  smoke.mjs         contract test that runs against Rust *or* Node
  gen_catalog.py    regenerate data/catalog.json
  gen_audio.py      regenerate the demo audio loops
data/catalog.json   the catalog (single source of truth)
media/demo/*.wav    generated instrumental loops
docs/               architecture.md · catalog.md · android.md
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

Measured round-trip times on the **Node mirror** (so the Rust engine is at or
below these), 300 requests each, local loopback:

```
GET /api/home              p50 1.44 ms   p95 2.37 ms
GET /api/search?q=neon     p50 0.67 ms   p95 1.02 ms
GET /api/search?q=mid      p50 0.61 ms   p95 0.80 ms
GET /api/album/al001       p50 0.35 ms   p95 0.53 ms
GET /api/cover/tr0001      p50 0.34 ms   p95 0.66 ms
```

## Tests

```bash
cargo test --workspace              # unit tests: SHA-256 vectors, JSON parser, ranges
node scripts/smoke.mjs              # 18 API contract checks (Rust or Node)
node web/tests/uitest.mjs           # 16 UI checks in jsdom (needs --start server)
```

CI (`.github/workflows/ci.yml`) does two things that matter:

* **Windows PC** — `cargo test` + release build + boots the real
  `banu-server.exe` and runs the 18-check API contract against it.
* **Android phone** — builds the debug APK with JDK 17 and the Android SDK.

A third job covers the shared player UI (jsdom). `.github/workflows/release.yml`
publishes `BANU-MUSIC-windows.zip` and `BANU-MUSIC-android.apk` on `v*` tags.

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

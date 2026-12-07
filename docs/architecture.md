# BANU MUSIC — architecture

## The one-line version

A **dependency-free Rust core** (catalog, search, library, queue) that powers
two **native** apps: a Win32 desktop application on Windows and a
Kotlin/Compose app on Android. No browser, no webview, no HTTP server anywhere
in the product.

```
   WINDOWS PC (Rust)                        ANDROID PHONE (Kotlin)
   crates/banu-win32                        android/
     Win32 window (CreateWindowExW)           Compose UI · Media3/ExoPlayer
     GDI renderer (double buffered)           background playback, lock screen
     WinMM waveOut audio
     catalog embedded in banu.exe
            │                                        │
            └──────────────────┬─────────────────────┘
                               ▼
        ┌──────────────────────────────────────────┐
        │  Rust core (zero external crates)        │
        │  crates/banu-core                        │
        │    • catalog + inverted search index     │
        │    • library (accounts, likes, playlists)│
        │    • queue (shared state machine)        │
        │    • JSON + SHA-256 (no deps)            │
        │  crates/banu-app → routing + JSON views  │
        └──────────────────────────────────────────┘
                               │
                 data/catalog.json · media/demo/*.wav
                 (the Windows app embeds the catalog in the exe)
```

## Crates

| crate | role | deps |
|---|---|---|
| `banu-core` | catalog, search, library, queue, JSON, SHA-256, transport-neutral `Request`/`Response` | **zero** |
| `banu-app` | request routing and JSON rendering, called in-process | `banu-core` |
| `banu-win32` | the Windows app: window, GDI renderer, WinMM player, `--selftest` | `banu-core` + Win32 system libs |
| `android/` | Kotlin + Compose + Media3 phone app | AndroidX, Media3 |

Zero external crates is a deliberate performance and reliability decision: no
version drift, no supply-chain surface, builds offline (`cargo build --offline`
works), and cold start is a few milliseconds because there is no async runtime
or TLS stack to initialise.

## The Windows app

```
main.rs        arg parsing (--selftest, --version) → wnd::run(data_root)
wnd.rs         WndProc: WM_PAINT, WM_TIMER (30 ms), mouse, keys, WM_GETMINMAXINFO
app.rs         App state, View{Home,Search,Library}, Action enum, layout + hit
               testing rebuilt on every paint, library.json persistence
gdi.rs         Canvas: compatible DC + bitmap back buffer, rounded rects,
               gradients, circles, triangles, clipped DrawTextW; plus a
               headless Recorder implementing the same Surface trait
audio.rs       WinMM waveOut (3 × 4096-sample buffers) + WAV decode/resample
search.rs      the in-process inverted index
selftest.rs    the headless walk-through CI runs
tests.rs       unit tests for layout, hits, likes, queue, WAV decoding
```

**Rendering** is immediate mode with a retained hit list: `paint()` clears the
hit list, draws the whole frame into the memory bitmap, and records a `Hit`
rectangle for every clickable region. Input is then exact for the pixels that
were actually drawn — no parallel layout pass to drift out of sync.

**Audio** opens the default device once at start-up. A `play_song` call fills
three buffers and returns; the 30 ms UI timer refills finished buffers and
reports position. Tap-to-sound is one buffer (~90 ms) with CPU near idle.

**State** is one `App` on the window (`GWLP_USERDATA`), freed on `WM_DESTROY`.
Likes are written to `library.json` beside the exe after each change.

**Selftest** paints through the same `paint()` code into a recording surface, so
CI validates real layout, real hit-testing, real WAV decoding and the real queue
without needing a desktop session.

## Android app

Compose UI over Media3: background playback, lock-screen and Bluetooth
controls, offline cache. It mirrors the PC app's visual language and shares the
catalog schema (`data/catalog.json`).

## Latency budget

| step | target | how |
|---|---|---|
| cold start | < 20 ms | catalog parsed once, no runtime to boot |
| paint a full frame | < 2 ms | one memory bitmap, one `BitBlt` |
| search keystroke | < 0.1 ms | inverted index + prefix expansion |
| tap → sound | ~90 ms | WinMM buffer already open, no page/asset load |
| seek | immediate | buffers reset to the new offset |
| tap → UI change | ≤ 30 ms | next timer tick, hover feedback immediate |

Engine-side measurements (same code, called in-process) remain:

```
home rows     p50 1.44 ms
search        p50 0.61–0.67 ms
album view    p50 0.35 ms
cover render  p50 0.34 ms
```

## API surface (in-process)

`banu_app::App::handle(&Request) -> Response` understands:

`GET  /api/health` · `GET /api/stats` · `GET /api/bootstrap`
`GET  /api/home` · `GET /api/browse`
`GET  /api/search?q=&limit=`
`GET  /api/tracks?genre=|language=|ids=`
`GET  /api/track/:id` · `GET /api/album/:id` · `GET /api/artist/:id` · `GET /api/genre/:name`
`GET  /api/cover/:id` (generated SVG)
`POST /api/auth/signup` · `POST /api/auth/login` · `GET /api/auth/me`
`GET  /api/me/library` · `GET /api/me/recent` · `POST /api/me/play` · `POST /api/me/import`
`POST /api/like/:id` (`{"liked":true|false}`)
`GET|POST /api/queue` · `POST /api/queue/next` · `POST /api/queue/prev` · `POST /api/queue/play`
`GET|POST /api/playlists` · `GET /api/playlist?id=` ·
`POST /api/playlist/tracks` · `POST /api/playlist/rename` · `POST /api/playlist/delete`

Nothing listens on a socket: the Windows app calls `handle` directly, which is
why there is no port to open and no server process to keep alive. The
`Request`/`Response` pair stays transport-neutral so a future phone ⇄ PC sync
mode can reuse the exact same routing.

## Scaling path

* Catalog to 100k tracks: index build ~300 ms at boot, memory ~120 MB. Replace
  `data/catalog.json` (same schema) and rebuild; nothing else changes.
* Phone ⇄ PC sync: put `Library` and `Queue` behind a small service speaking the
  same routes; the apps keep their own in-process calls for everything local.

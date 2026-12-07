# BANU MUSIC — architecture

## The one-line version

A **dependency-free Rust engine** (search, catalog, library, queue, HTTP) with
thin native front ends on the **two target platforms** — the PC player UI served
by the engine inside an app window, and a Kotlin/Media3 Android app — both
talking to the *same* JSON API.

```
   ANDROID PHONE (Kotlin)                WINDOWS PC (Rust + JS)
   Compose UI · Media3/ExoPlayer         player UI in a chromeless
   background playback, lock screen      Edge/Chrome window (--app)
            │                                      │
            └──────────────┬───────────────────────┘
                           ▼
        ┌──────────────────────────────────────────┐
        │  Rust engine (zero external crates)      │
        │  crates/banu-core                       │
        │    • catalog + inverted search index    │
        │    • library (users, likes, playlists)  │
        │    • queue (atomic, multi-device)       │
        │    • HTTP/1.1 keep-alive + Range        │
        │    • SHA-256 auth (no deps)             │
        │  crates/banu-server-app → routes        │
        │  crates/banu-server     → .exe          │
        └──────────────────────────────────────────┘
                           │
             data/catalog.json · data/library.json
             media/demo/*.wav  (generated)
```

## Crates

| crate | role | deps |
|---|---|---|
| `banu-core` | catalog, search, library, queue, HTTP, JSON, SHA-256 | **zero** |
| `banu-server-app` | request routing + JSON API surface | `banu-core` |
| `banu-server` | the `banu-server` binary (flags, banner, boot) | both above |
| `android/` | Kotlin + Compose + Media3 phone app | AndroidX, Media3, OkHttp |
| `desktop/banu-desktop` | *optional* Tauri installer wrapper (own workspace) | tauri |

Zero external crates for the engine is a deliberate performance and reliability
decision: no version drift, no supply-chain surface, builds offline
(`cargo build --offline` works), and cold start is ~2 ms because there is no
async runtime or TLS stack to initialise.

## Latency budget

Targets on a mid-range Android phone and a laptop, measured against the engine:

| step | target | how |
|---|---|---|
| cold start | < 10 ms | no runtime, index built once at boot |
| `GET /api/home` | < 2 ms | pre-rendered JSON from memory, no DB |
| search (prefix, 300 tracks) | < 0.1 ms | inverted index + prefix expansion |
| search at 100k tracks | < 1 ms | same index, only posting lists touched |
| first audio byte | < 50 ms LAN | keep-alive conn + `Range:` + `TCP_NODELAY` |
| seek | instant | HTTP 206 partial responses, no re-download |
| tap → UI change | < 16 ms | render from cache, reconcile after |

The header pill in the UI shows the live round-trip time of your last request;
`GET /api/stats` exposes p50/p95/p99 for the current process.

## Concurrency model

* One accept loop, one **thread per connection**, keep-alive with a 30 s idle
  timeout. For a music app (a handful of long-lived connections per client) this
  beats a reactor: no task scheduling on the hot path, and blocking file reads
  for audio never stall other clients.
* Catalog is **immutable** after boot → served without locks.
* Library is behind a single `RwLock`; writes persist a small JSON file
  atomically (write temp + rename).
* Queue is a `Mutex<State>` held for microseconds; `next()` is the atomic claim
  that keeps two devices in step.

## API

`GET  /api/health` · `GET /api/stats` · `GET /api/bootstrap`
`GET  /api/home` · `GET /api/browse`
`GET  /api/search?q=&limit=`
`GET  /api/tracks?genre=|language=|ids=`
`GET  /api/track/:id` · `GET /api/album/:id` · `GET /api/artist/:id` · `GET /api/genre/:name`
`GET  /api/cover/:id` (generated SVG, cacheable)
`POST /api/auth/signup` · `POST /api/auth/login` · `GET /api/auth/me`
`GET  /api/me/library` · `GET /api/me/recent` · `POST /api/me/play` · `POST /api/me/import`
`POST /api/like/:id` (`{"liked":true|false}`)
`GET|POST /api/queue` · `POST /api/queue/next` · `POST /api/queue/prev` · `POST /api/queue/play`
`GET|POST /api/playlists` · `GET /api/playlist?id=` ·
`POST /api/playlist/tracks` · `POST /api/playlist/rename` · `POST /api/playlist/delete`
`GET  /media/demo/*.wav` (Range-enabled audio)

Auth is `Authorization: Bearer <token>` (or `?auth=` for `<audio>`/`<img>` tags,
which cannot set headers).

## Why the two servers?

* `crates/*` — **the product.** Rust, authoritative, what ships.
* `scripts/serve.mjs` — a faithful Node mirror used for the browser preview and
  CI web tests. `scripts/smoke.mjs` is the shared contract: it runs against
  either runtime, so the two can never drift silently.

## Scaling path

* Catalog to 100k tracks: index build ~300 ms at boot, memory ~120 MB. Replace
  `data/catalog.json` (same schema) and rebuild; nothing else changes.
* Multiple instances: move `Library` and `Queue` behind Postgres/Redis — the
  API layer does not change.
* TLS: put Caddy/nginx in front, or add `rustls` behind a feature flag.

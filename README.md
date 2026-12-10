# BANNU MUSIC

A premium cross-platform music player for **Windows** and **Android**, built from one
shared codebase: a **Rust** core, a **Tauri 2** shell, and a **TypeScript + HTML/CSS**
interface rendered in the app's own window.

There is no browser tab, no local web server and no fake data. Every list on screen
came from a real provider or from your own files.

## What it actually plays

Honesty is the design constraint, so the source of every track is visible in the UI.

| Provider | Catalogue | Playback | Notes |
| --- | --- | --- | --- |
| **Audius** | Independent artists on the Open Audio Protocol | **Full songs** | No DRM; supports seeking (HTTP Range). Optional free API key raises the rate limit. |
| **Deezer** | 90M+ tracks (largest open catalogue) | **30-second previews** | Used for search, artwork, charts. Full tracks require a Deezer licence. |
| **iTunes Search** | Apple's catalogue, strong Indian-regional coverage | **30-second previews** | Metadata + artwork up to 600×600. |
| **Internet Archive** | 157,000 openly licensed releases across the netlabel, live-music, music and 78 rpm collections | **Full songs** | Public-domain and Creative-Commons audio only. Every query requires a declared licence *and* a moderated music collection, so unauthorised uploads of commercial albums cannot appear. |
| **Openverse** | Openly licensed audio indexed by Automattic (Jamendo, Wikimedia, Freesound) | **Full songs** | No key. Complete songs, not previews; every row carries its licence and attribution. |
| **Radio Browser** | ~50,000 community-indexed public radio streams, incl. 45,000+ Indian stations | **Live stream** | Continuous, unseekable, no duration — the player says so instead of drawing an empty bar. Dead stations are filtered out. |
| **Local files** | Your disk (MP3, FLAC, M4A, WAV, OGG, Opus, AIFF…) | **Full songs**, offline | Tags and embedded cover art are read from the files. |

Lyrics come from **LRCLIB**, a free community database with time-synced lines. No key,
no scraping: the player highlights the line that matches the playhead, and a miss is
reported as a miss.

A track row is labelled **Full**, **30s**, **Local**, or **LIVE**. Tracks no provider
can stream are shown but never given a working play button — the reason is available on
hover.

### Why a song used to stop at 0:30

Deezer and iTunes are the two richest catalogues and the two that only license a
preview, so a search for a popular song returned a real match with 30 seconds of audio.
That is not fixed by pretending otherwise; it is fixed by having somewhere else to go.
Search now merges the full-length sources in (time-boxed, in parallel) and **upgrades a
preview row in place** when a complete copy of the same song exists — the row keeps its
position in the list, but pressing play gives the whole track. Where no licensed
full-length source exists, the row still says **30s**, because that is the truth.

Nothing here bypasses DRM or a subscription. Full-length streaming comes from Audius
(artists publishing their own audio), the Internet Archive and Openverse (openly
licensed material) and your own files; the preview providers are used strictly as
catalogues and preview sources.

## What works

- **Merged search** across all providers, de-duplicated by title + primary artist; a
  preview and a full version of the same song collapse into one row that plays the full
  version.
- **Real playback**: play/pause, next/previous, seek, volume/mute, shuffle, repeat
  one/all, queue management, pre-buffered next track, resume last session, buffering
  indicator, stream-error recovery, background playback.
- **Windows system integration**: hardware media keys and the "now playing" panel via
  the Windows System Media Transport Controls, driven from Rust.
- **Android**: back navigation, touch-sized controls, bottom navigation, mini player,
  full-screen player, background audio through the WebView media session.
- **Local library**: folder scanning with tag/metadata extraction, FTS5 search over your
  files, embedded artwork extraction, local playlists.
- **Persistence**: SQLite for the library, likes, playlists, play history and settings.
- **Offline**: 30-second previews can be downloaded and played with no connection.
  Full streams stay online — and the app says so instead of offering a broken button.

## What is deliberately not there

- LRCLIB coverage is community-maintained: newer and regional releases are sometimes
  missing, and instrumental tracks have no lyrics by definition. The pane says so.
- No full-track downloads for licensed streaming services.
- No account system, no telemetry, no analytics.

## Screens

![Home](docs/screens/home.png)

| | |
|---|---|
| ![Liked songs](docs/screens/liked-songs.png) | ![Library](docs/screens/library.png) |
| ![Full player](docs/screens/full-player.png) | ![Synced lyrics](docs/screens/lyrics.png) |
| ![Album](docs/screens/album-detail.png) | ![Artist](docs/screens/artist-detail.png) |
| ![Charts](docs/screens/charts.png) | ![Profile](docs/screens/profile.png) |
| ![Settings](docs/screens/settings.png) | ![Explore](docs/screens/explore.png) |

The expanded player is a three-pane workspace — now playing, a live lyrics
sidecar driven by LRCLIB timings, and the queue — rather than a single hero view:

![Player workspace](docs/screens/full-player.png)

<table><tr>
<td><img src="docs/screens/mobile-home.png" width="300" alt="Home on a phone"></td>
<td><img src="docs/screens/mobile-liked.png" width="300" alt="Track list on a phone"></td>
</tr></table>

*(Rendered from the app at 1440×900 and 400×860. Cover art is served by the
providers; where a provider has no image the app draws a seeded gradient with
the artist initials, which is what most of these screenshots show.)*

Home, Explore, Global search, Trending, New releases, Artists (+ artist page),
Albums (+ album page), Playlists (+ playlist page), Liked songs, Recently played,
Music library, Local music, Downloads, Lyrics, Queue, Settings, About, plus a
full-screen player and a genre/language feed. Desktop uses a sidebar and a
persistent player bar; mobile uses bottom navigation, a mini player and a
touch-sized layout.

### Loading contract

Every screen must paint immediately and settle within a bounded time:

1. The router awaits **only** the lazily-loaded module chunk, never a view's own
   network call. Views paint their chrome synchronously and fill content after.
2. Any background fetch goes through `runLoad()` in `src/views/helpers.ts`, which
   enforces a hard deadline (20s for providers, 12s for the database) and calls
   exactly one of `onResult`, `onError`, or `onTimeout`.
3. A render token discards results from superseded navigations, so a slow screen
   can never paint over a newer one.

Without this, a slow provider leaves a spinner running forever — which is
indistinguishable from a crash. That was the "stuck on Loading" bug.

### UI notes

**Visual identity.** Warm charcoal rather than blue-black (`#141917` ground,
`#191F1E` raised), a single copper accent (`#955C2D` → `#C2743A`) with deep teal
(`#2F5A61`) as the secondary, and stone neutrals (`#AEA191`) that all carry a
little ochre. Artwork fallbacks are seeded from ten earthy gradients, so a grid of
missing covers looks like a considered set rather than repeated blue tiles. There
is no purple anywhere: the app should not look like every other dark-mode app.

The interface is hand-written DOM over a small design system
(`src/styles/app.css`, ~1.2k lines of custom properties and components); there
is no CSS framework and no component runtime. Two rules matter for performance:

- The player emits on every `timeupdate` (~4×/s). `shell.ts` therefore gates all
  artwork and text mutation behind a track-signature check, and on ticks only
  writes scrub/volume widths and the two time labels. Rebuilding the player
  chrome per tick was the original source of playback jank.
- Long lists use `content-visibility: auto` with a `contain-intrinsic-size`, and
  scrolling is `scroll-behavior: auto` — smooth scrolling on a 300-row list is a
  measurable frame-time cost for no benefit.
- There is **no `backdrop-filter` on the persistent player bar**. It forced the
  compositor to re-blur the scrolling page underneath on every frame and was the
  main cause of scroll lag. The only backdrop blur left is the 62px glass header,
  which is applied *after* the page starts scrolling.

Motion is deliberately narrow: every transition animates `transform` or
`opacity` only, so it runs on the compositor and never triggers layout or paint
of the list underneath. Durations are 120–260ms, screens fade up 9px on entry,
shelves stagger 40ms apart (capped at five), and nothing loops except the tiny
shimmer on skeletons and the 10px "now playing" pulse. All of it is disabled
under `prefers-reduced-motion: reduce`.

Measured with an automated harness that scrolls a 12-row list for two seconds
while sampling `requestAnimationFrame`: 119 frames, mean 16.67ms, p95 16.7ms,
**0 frames over 32ms** — i.e. a locked 60fps with no dropped frames.

View screens are code-split (`src/views/*.ts`), so only the visited route's
markup ships.

`src/dev/mock.ts` provides a fixture bridge for `npm run dev` in a plain browser
(the Tauri IPC is absent there). It is imported behind `import.meta.env.DEV` and
is stripped from production builds by Vite's dead-code elimination.

## Engineering skills

`skills/` holds the working rules for this codebase, one file per concern. Read
the relevant one before changing that area — they encode the specific bugs this
project has already hit, not generic advice.

| Skill | Use it when |
|---|---|
| [music-product-design](skills/music-product-design/SKILL.md) | designing or changing any catalogue screen |
| [premium-ui-engineering](skills/premium-ui-engineering/SKILL.md) | touching `app.css` or component DOM |
| [rust-tauri-engineering](skills/rust-tauri-engineering/SKILL.md) | adding a command, provider or DB change |
| [music-provider-integration](skills/music-provider-integration/SKILL.md) | adding or adjusting a music source |
| [audio-playback-engineering](skills/audio-playback-engineering/SKILL.md) | player, queue, media session |
| [android-platform-integration](skills/android-platform-integration/SKILL.md) | background audio, notifications, mobile layout |
| [testing-and-quality](skills/testing-and-quality/SKILL.md) | before any release |

## Development

Requirements: Node 22+, Rust (stable), and the platform prerequisites from the
[Tauri guide](https://tauri.app/start/prerequisites/). Android needs the NDK.

```bash
npm install
npm run dev            # Vite dev server on :1420
npm run tauri dev      # Tauri window with hot reload
npm run typecheck      # tsc --noEmit
npm run build          # typecheck + production bundle into dist/

cd src-tauri
cargo test             # provider mapping, de-duplication, DB, cache rules
```

Provider requests all happen in Rust, so the webview keeps a closed CSP and no API key
ever reaches the frontend. An Audius key can be pasted into **Settings → Providers** and
is stored in your local database.

## Builds

`.github/workflows/build.yml` produces:

- **Windows x64** — MSI and NSIS installers plus a portable zip.
- **Android** — release APKs for arm64 and armv7 (universal APK optional).

Artifacts are attached to the run; tagged pushes (`v1.0.0`) publish a GitHub Release.
`.github/workflows/ci.yml` runs formatting, tests and typechecking on every push.

### Release signing

Never commit keys. Add these repository secrets (`Settings → Secrets and variables →
Actions`):

| Secret | Purpose |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | `base64 -w0 release.keystore` of your Android signing key |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore password |
| `ANDROID_KEY_ALIAS` | Key alias inside the keystore |
| `ANDROID_KEY_PASSWORD` | Key password |
| `RELEASE_TOKEN` | A fine-grained personal access token with `Contents: Read and write` on this repository, used to publish tagged builds as Releases |

Without them the APK is built unsigned (installable after allowing unknown sources).
Windows installers are unsigned; sign them with `signtool` and your own certificate if
you distribute publicly.

## Layout

```
src/                 TypeScript UI — 19+ screens, player engine, IPC bridge
src-tauri/src/       Rust core
  providers/         Audius, Deezer, iTunes, Internet Archive, Openverse,
                     Radio Browser, LRCLIB (lyrics),
                     local-file adapters
  aggregator.rs      concurrent search, de-duplication, ranking, caching
  db.rs              SQLite: library, likes, playlists, history, settings
  cache.rs           offline previews (and why full streams are not cached)
  commands.rs        the IPC surface
  lib.rs             app setup + Windows media controls
.github/workflows/   CI and platform builds
```

## Releases

Download the latest installers and APKs from the
[releases page](https://github.com/saksham123107-pixel/BANNU-MUSIC/releases):
`BANNU.MUSIC_<version>_x64_en-US.msi`, `BANNU.MUSIC_<version>_x64-setup.exe`,
`BANNU-MUSIC-portable.zip` (no installer) and `BANNU-MUSIC-universal.apk`
(sideload on Android).

## Licensing notes

Provider metadata and previews are used under the terms of the public Deezer and iTunes
APIs; Audius streams are published by the artists themselves. BANNU MUSIC does not
host, mirror or redistribute audio.

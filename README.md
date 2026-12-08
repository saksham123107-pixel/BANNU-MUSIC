# BANU MUSIC

**Every genre. Every mood. Almost no latency.**
A music app for **Windows and Android**. The PC version is a **real desktop
application** — its own window, its own renderer, its own audio. It never opens
a browser.

```
BANU MUSIC  ·  Windows app + Android app
  catalog   303 tracks · 64 albums · 48 artists · 12 genres · 8 languages
  Windows   one .exe (banu.exe) · 0 crates.io dependencies · catalog inside it
  tap → sound   ~90 ms (one 22.05 kHz buffer) · UI tick 30 ms · CPU near idle
```

---

## The Windows app

`crates/banu-win32` builds `banu.exe`: a **native Win32 program**.

| | |
|---|---|
| Window | `CreateWindowExW` + our own `WndProc` — a normal Windows app window |
| UI | drawn by us with **GDI** (double-buffered back buffer, rounded cards, gradients, clipped text) — no HTML, no CSS, no webview |
| Audio | **WinMM** (`waveOut*`), 22.05 kHz mono 16-bit, 3 small queued buffers |
| Data | catalog + search index **compiled into the .exe** (`include_str!`), likes saved to `library.json` next to it |
| Network | none. No localhost server, no port 8080, nothing to open in a browser |

```powershell
cargo build --release -p banu-win32      # → target\release\banu.exe
.\target\release\banu.exe                # double-click it too — that's the app
```

Keep `banu.exe` beside the `media\` and `data\` folders (the release zip already
does). Keyboard: `Space` play/pause, `←`/`→` previous/next, `/` search,
`Esc` clear.

CI has no display, so the app also proves itself headlessly:

```powershell
.\target\release\banu.exe --selftest
# PASS catalog tracks             303 tracks
# PASS home paints                412 draw calls, 57 labels
# PASS hit-testing a card         (312, 468) → true
# ...
# SELFTEST OK
```

`--selftest` builds the catalog, paints every screen through the same layout
code the window uses, clicks real controls by their hit rectangles, decodes the
shipped WAVs and walks the queue. Any panic, blank frame or dead click fails
the build.

### What you can do in it

| | |
|---|---|
| **Browse** | Home with "Made for you" / "Trending" shelves + 12 genre rows, album and artist cards |
| **Search** | type anywhere → ranked results over title, artist, album, genre, language |
| **Player** | queue, next/prev, play/pause, seek bar, volume, shuffle all, now-playing bar with live position |
| **Library** | liked songs, your queue, persisted between runs |
| **Artwork** | covers generated in-process (a hue per id) — no image files to ship |

## The Android app

`android/` is a native Kotlin app (Compose + Media3): background playback,
lock-screen and Bluetooth controls, the same visual language as the PC app.

```bash
cd android && ./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

The APK is built by CI on every push (**Actions → CI → Android phone · APK**).
It is offline too: the catalogue and the demo audio ship inside the APK, and
likes, playlists and the queue are stored on the device — no account, no server.

## Shared engine

Both apps are different languages on purpose — but the catalogue, search
ranking, library and queue rules live in one zero-dependency Rust crate, so
behaviour cannot drift.

```
crates/banu-core/   engine: catalog, inverted-index search, queue, library,
                    JSON, SHA-256                          (no external crates)
crates/banu-app/    the in-process API surface (routing + JSON rendering);
                    used by tests and reusable by any future embedder
crates/banu-win32/  the Windows app (Win32 + GDI + WinMM), plus --selftest
android/            Kotlin + Compose + Media3 phone app (real Gradle project)
scripts/            gen_catalog.py · gen_audio.py · ci-run.sh · report-ci.sh
data/catalog.json   the catalog (single source of truth)
media/demo/*.wav    generated instrumental loops the app plays
docs/               architecture.md · catalog.md · android.md
```

## Latency, measured not promised

There is no network in the loop at all on the PC: the catalog is parsed once at
start-up, search is an in-memory inverted index, and a click goes straight from
our hit-test to `waveOutWrite`.

* **UI → sound**: one 4096-sample buffer at 22.05 kHz ≈ 90 ms, CPU near idle.
* **Paint**: full frame redrawn into a memory bitmap and blitted once — no
  flicker, no compositor.
* **Search**: `HashMap<token, Vec<track>>` with prefix expansion; a keystroke
  touches a few posting lists, not 303 tracks.

The engine calls behind those screens are plain function calls (no HTTP), and
they stay that fast:

```
home()                 p50 1.44 ms   p95 2.37 ms
search("neon")         p50 0.67 ms   p95 1.02 ms
album("al001")         p50 0.35 ms   p95 0.53 ms
```

## Tests

```bash
cargo test --workspace                  # engine + app-layer + desktop app logic
cargo test -p banu-win32                # paints frames, clicks cards, decodes WAVs
cargo run -p banu-win32 -- --selftest   # the same walk-through CI runs
```

CI (`.github/workflows/ci.yml`):

* **Windows PC · native app** — `cargo test --workspace`, release build,
  asserts `banu.exe` exists, then runs `banu.exe --selftest` and requires
  `SELFTEST OK`.
* **Android phone · APK** — debug APK with JDK 17 + Android SDK 35.
* **Engine** — `cargo test -p banu-core -p banu-app` on Linux (fast feedback).

Every failing CI step also posts its own log back onto the commit
(`scripts/ci-run.sh` → `scripts/report-ci.sh`), so a red build is readable
without downloading anything. `.github/workflows/release.yml` publishes
`BANU-MUSIC-windows.zip` (banu.exe + media + data + docs) and the APK on `v*`
tags.

## About the catalogue

This repo ships a **generated** demo catalogue (fictional artists, original
generated audio loops) — it is published, not pirated. Spotify's catalogue is
DRM-licensed and cannot legally be bundled; `docs/catalog.md` shows how to point
BANU at files you own, Jamendo/FMA (Creative Commons) or a commercial DSP deal,
plus the one-command import of a user's own Spotify *liked songs*.

## Roadmap

- [ ] Opus (`.ogg`) decoding so smaller files stream from a licensed source
- [ ] Gapless playback with a preloaded next track
- [ ] Lyrics (`.lrc`) with time-synced scrolling
- [ ] Phone ⇄ PC sync of likes and the queue (the engine's `Request`/`Response`
      types are already transport-neutral)
- [ ] Android Auto browse trees

## License

MIT for the code. The demo catalog and audio are generated and covered by the
same license.

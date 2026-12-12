# Vendored reference code

Code in this directory was **portable enough to port, and is kept as a named
reference** rather than copied wholesale. Nothing here is built into the app
from this directory — the compiled versions live under `src-tauri/src/`.

## `spotless/`

Source: <https://github.com/Dj2Swagittarius/spotless> — **MIT licensed**
(see `vendor/spotless/LICENSE`; the upstream README says GPL-3.0 but the
licence file shipped in the repo is MIT, and the licence file is what governs).

Pulled in on request for reference while rebuilding playback. That project is a
**self-hosted server for your own music files** (Next.js + SQLite, ffmpeg for
transcoding), so there is no provider client, no yt-dlp and no catalogue code in
it to take. What it does have is production-grade audio delivery for a web
player, and three pieces were worth having:

| Their file | What was taken | Where it landed |
|---|---|---|
| `src/lib/streaming.ts` (`parseRange`, `fileValidators`, `isNotModified`, `ifRangeMatches`) | RFC 9110 byte-range and conditional-request handling, with its edge cases | ported to `src-tauri/src/byterange.rs` (same spec citations retained) |
| `src/lib/streaming.ts` (architecture) | serve audio through your own backend instead of pointing the player at a third-party CDN | `src-tauri/src/stream_proxy.rs` |
| `src/lib/adaptive.ts` | quality ladder + "auto downshift on stall" policy | design notes in `docs/playback.md`; not implemented yet |

Licence: MIT, so carrying the reference files here is permitted with the
copyright notice attached. The ported module keeps an attribution header
naming the source file.

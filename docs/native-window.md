# A native desktop window with **zero** dependencies

The Tauri shell in `desktop/` gives you an installer (.msi / .dmg / .AppImage)
but pulls tauri from crates.io. If you want the PC app to stay dependency-free
too, you have two good options.

## Option A — open a chromeless app window (recommended)

Ship the engine plus one of these tiny launchers. It is still "the PC app":
a real window, an app icon, no browser chrome.

**Windows** — `banu.bat` next to `banu-server.exe`:

```bat
start "" msedge --app=http://127.0.0.1:8080/web/ --window-size=1280,820
```

**macOS** — `BANU.app/Contents/MacOS/banu`:

```sh
#!/bin/sh
open -na "Google Chrome" --args --app=http://127.0.0.1:8080/web/ --window-size=1280,820
```

**Linux** — `~/.local/share/applications/banu.desktop`:

```ini
[Desktop Entry]
Name=BANU MUSIC
Exec=google-chrome --app=http://127.0.0.1:8080/web/ --window-size=1280,820 %U
Type=Application
Icon=/opt/banu/icon.png
Categories=AudioVideo;Audio;Player;
```

## Option B — Windows-only native WebView2

`webview2` can be bound through the Win32 COM API. That needs a lot of `unsafe`
FFI, so do it in its own crate:

```rust
// crates/banu-win32/src/main.rs  (not in the offline workspace)
// 1. CreateCoreWebView2EnvironmentWithOptions
// 2. CreateCoreWebView2Controller over an HWND from CreateWindowExW
// 3. Navigate to http://127.0.0.1:8080/web/
```

`windows` crate (crates.io) makes this ~150 lines. Use it only if you need
Windows-specific shell integration (jump lists, thumbar buttons, tray).

## Why this is not a compromise

The web client already:

* runs offline via the service worker,
* installs as a PWA (`beforeinstallprompt` → **Install app**),
* supports media keys, `MediaSession` metadata and lock-screen controls,
* renders at 60 fps with no framework and ~30 KB of JS,
* streams with HTTP Range so seeking is instant.

On a PC, a WebView *is* the native rendering path — Electron-scale memory waste
buys nothing here.

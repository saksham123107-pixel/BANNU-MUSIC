# Sidecar binaries

`yt-dlp` is bundled as a Tauri **sidecar**: a real executable shipped next to
the app so the user never installs Python or `pip`.

The binary is **not committed** (it is ~30 MB and platform-specific). CI
downloads it before `tauri build` — see `.github/workflows/build.yml`,
"Fetch yt-dlp sidecar". The expected filename includes the Rust target triple,
which is what Tauri requires:

```
yt-dlp-x86_64-pc-windows-msvc.exe
```

For a local Windows build:

```bash
mkdir -p src-tauri/binaries
curl -L -o src-tauri/binaries/yt-dlp-x86_64-pc-windows-msvc.exe \
  https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe
```

If the file is missing the app still builds and runs: the Web provider simply
reports itself unavailable and every other provider keeps working.

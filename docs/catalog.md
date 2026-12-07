# Catalog, audio and licensing

## What ships in this repo

`data/catalog.json` is a **generated demo catalog**: 303 tracks, 64 albums,
48 artists across 12 genres and 8 languages (Hindi, Punjabi, Tamil, Telugu,
Bengali, English). Artist and song names are fictional and generated —
nothing here is copied from a real catalogue, so the repo is safe to publish.

`media/demo/*.wav` are **generated instrumental loops** (Python stdlib, no
samples). Each is a different key/tempo/timbre, 18 s, ~775 KB, mono 22 kHz.
Every row in the UI is audible: the player falls back to the demo loop for a
track's genre when the track has no licensed stream of its own.

Regenerate everything:

```bash
python3 scripts/gen_audio.py     # 12 demo loops  → media/demo/
python3 scripts/gen_catalog.py   # catalog.json   → data/
python3 -c "import json;d=json.load(open('data/catalog.json'));json.dump(d['genreDemo'],open('media/demo/index.json','w'))"
```

## The important part: real music

BANU MUSIC is built to be a **real** music app. It does not, and cannot, ship
Spotify's catalogue — those streams are DRM-protected and licensed per-user,
and redistributing them would be piracy. What it does give you is a player
whose data layer is ready for any catalogue you are allowed to use:

| source | how to plug it in | licensing |
|---|---|---|
| Your own files | drop files in `media/`, set `audio` on the track | yours |
| Jamendo / Free Music Archive | fetch metadata + stream URL, write into the schema | CC / per-track |
| Deezer / Spotify Web API | use for **metadata** only, stream via their SDK | per-API ToS |
| Commercial DSP | sign a distribution deal | commercial |

### Turning your own library into a catalog

```python
import json, os, hashlib

tracks, albums, artists = [], [], []
root = "media/local"
for i, fname in enumerate(sorted(os.listdir(root)), 1):
    title = os.path.splitext(fname)[0]
    tid = f"tr{i:04d}"
    tracks.append({
        "id": tid, "title": title,
        "artistId": "ar_me", "artist": "My Library",
        "albumId": "al_me", "album": "Imported",
        "durationMs": 0, "genre": "Imported", "language": "Unknown",
        "year": 2026, "trackNo": i, "explicit": False, "popularity": 50,
        "audio": f"/media/local/{fname}",
    })
artists.append({"id": "ar_me", "name": "My Library", "monthlyListeners": 0, "genres": ["Imported"]})
albums.append({"id": "al_me", "title": "Imported", "artistId": "ar_me",
               "artist": "My Library", "year": 2026, "genre": "Imported",
               "language": "Unknown", "trackIds": [t["id"] for t in tracks]})
json.dump({"version": 1, "artists": artists, "albums": albums, "tracks": tracks},
          open("data/catalog.json", "w"))
```

Then rebuild both apps: `cargo build --release -p banu-win32` (the catalog is
`include_str!`-ed into `banu.exe`) and `cd android && ./gradlew assembleDebug`
(the same file is copied into the APK's assets). Duration comes from an
`ffprobe` pass if you want accurate times; the engine does not require it.

### Importing from Spotify

Users can bring their library across: **Library → Import from Spotify CSV**.
Export "Liked Songs" from a Spotify account page, pick the CSV, and the importer
matches rows by title + artist against the catalog. It handles both
`Track, Artist, Album` and `#, Track, Artist` layouts.

## Schema

```jsonc
{
  "artists": [{ "id": "ar001", "name": "...", "monthlyListeners": 1234,
                "genres": ["Bollywood"], "language": "Hindi" }],
  "albums":  [{ "id": "al001", "title": "...", "artistId": "ar001", "artist": "...",
                "year": 2024, "genre": "Bollywood", "language": "Hindi",
                "trackIds": ["tr0001"] }],
  "tracks":  [{ "id": "tr0001", "title": "...", "artistId": "ar001", "artist": "...",
                "albumId": "al001", "album": "...", "durationMs": 191691,
                "genre": "Bollywood", "language": "Hindi", "year": 2017,
                "trackNo": 1, "explicit": false, "popularity": 50,
                "audio": "/media/demo/demo08.wav" }],
  "genreDemo": { "Bollywood": "/media/demo/demo08.wav" }
}
```

`popularity` (0–100) drives ranking and the "Made for you" row. `audio` may be
`null` — the client then uses the genre demo clip.

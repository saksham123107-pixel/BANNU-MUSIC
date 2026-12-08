# BANU MUSIC · Android app

Kotlin + Jetpack Compose + Media3/ExoPlayer. A real Gradle project in
`android/` — CI builds the APK on every push.

The app is **fully offline**: the asset source set points straight at the repo's
`data/` and `media/` folders (`app/build.gradle.kts`), so `catalog.json` and
`demo/*.wav` are packaged into the APK with no server to run and nothing to
configure.

```
android/
  settings.gradle.kts · build.gradle.kts · gradle.properties
  app/build.gradle.kts · proguard-rules.pro
  app/src/main/AndroidManifest.xml
  app/src/main/res/{values,drawable}/
  app/src/main/java/music/banu/
    BanuApplication.kt   app start: parse the bundled catalog once
    BanuApi.kt           models + local catalog index (search, likes, playlists)
    BanuViewModel.kt     StateFlow state holder
    MainActivity.kt      Compose UI (Home / Search / Library / Player)
    PlayerService.kt     Media3 background playback + lock screen
```

## Build

```bash
# requirements: JDK 17+, Android SDK (ANDROID_HOME)
cd android
./gradlew assembleDebug        # → app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

`./gradlew` is a bootstrap script (no binary wrapper jar is committed): it uses
`$GRADLE_HOME`, then `gradle` on `PATH`, then downloads Gradle 8.10.2 once.
If you prefer the standard wrapper, run `gradle wrapper --gradle-version 8.10.2`
once and the script will use it from then on.

Or straight from CI: **Actions → CI → Android phone · APK** → download
`banu-music-android-debug`.

## Where the data comes from

```
data/catalog.json  →  assets/catalog.json   (parsed at start-up, ~5 ms)
media/demo/*.wav   →  assets/demo/*.wav     (played straight from the APK)
data/ + media/ are Android asset source dirs — the APK reads them directly.
```

Likes, playlists, history and the queue live in `SharedPreferences` — the phone
is self-contained, exactly like `banu.exe` on Windows. Covers are drawn in
Compose from a hue derived from the track id, so there are no image files and no
image requests either.

To ship a licensed catalogue instead, replace `data/catalog.json` (same schema,
see `docs/catalog.md`); tracks whose `audio` is an `https://` URL stream from
that URL, everything else uses the bundled demos.

## Latency notes

* No network at all: the catalog is a local index and audio is an asset.
* Search is debounced 40 ms and answered by the in-memory inverted index.
* ExoPlayer reads `asset:///android_asset/demo/…` — no buffering delay, no
  Range requests; seeking is instant.
* Covers are `Brush.linearGradient` + initials, drawn by Compose.

# BANU MUSIC · Android app

Kotlin + Jetpack Compose + Media3/ExoPlayer. A real Gradle project in
`android/` — CI builds the APK on every push.

```
android/
  settings.gradle.kts · build.gradle.kts · gradle.properties
  app/build.gradle.kts · proguard-rules.pro
  app/src/main/AndroidManifest.xml
  app/src/main/res/{values,drawable}/
  app/src/main/java/music/banu/
    BanuApplication.kt   app + shared OkHttp client
    BanuApi.kt           models, JSON, networking
    BanuViewModel.kt     StateFlow state holder
    MainActivity.kt      Compose UI (Home / Search / Library / Player / Auth)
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

## Point it at your PC

`BanuApi.base` defaults to `http://10.0.2.2:8080` — the emulator's route to the
host machine. On a real phone:

1. Start the engine on your PC: `banu-server --host 0.0.0.0 --port 8080`
2. Find your LAN IP (`ipconfig` → `192.168.x.x`)
3. In the app, call `BanuApi.setBase("http://192.168.1.7:8080")`
   (or change the default in `BanuApi.kt`).

Both devices must be on the same Wi-Fi. For internet use, put the engine behind
HTTPS (Caddy/nginx) and set the https URL.

## Phone ⇄ PC sync

Both apps speak to the same queue, so:

* play a song on the phone → **Next** on the PC skips with it,
* likes and playlists written on either device appear on the other,
* `myLibrary`, `recent` and `top genres` are computed server-side once.

## Latency notes

* One process-wide `OkHttpClient` (connection reuse, no handshake per tap).
* Search is debounced 90 ms and answered by the inverted index (< 1 ms).
* ExoPlayer starts after ~1 s of buffered media; the buffer knobs in
  `PlayerService` are tuned for that.
* `MediaItem` Range requests mean seeking does not re-download.
* Covers are small generated SVGs, cached by Coil.

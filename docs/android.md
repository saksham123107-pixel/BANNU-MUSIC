# BANU MUSIC · Android app (Kotlin + Media3)

The phone client. Kotlin/Compose for UI and playback (the platform's audio stack
is the fastest path on Android), talking to the same Rust API the PC and web
clients use — so search, queue, likes and playlists are shared across devices.

```
android/
  app/src/main/java/music/banu/BanuApp.kt        # Compose UI + API client + ViewModel
  app/src/main/java/music/banu/PlayerService.kt  # Media3 background playback
```

## Gradle module files

`android/settings.gradle.kts`

```kotlin
pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositories { google(); mavenCentral() }
}
rootProject.name = "BANU MUSIC"
include(":app")
```

`android/app/build.gradle.kts`

```kotlin
plugins {
    id("com.android.application") version "8.7.0"
    id("org.jetbrains.kotlin.android") version "2.0.21"
    id("org.jetbrains.kotlin.plugin.serialization") version "2.0.21"
}

android {
    namespace = "music.banu"
    compileSdk = 35
    defaultConfig {
        applicationId = "music.banu"
        minSdk = 24
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}

dependencies {
    val compose = "1.7.5"
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.compose.ui:ui:$compose")
    implementation("androidx.compose.material3:material3:1.3.1")
    implementation("androidx.media3:media3-exoplayer:1.5.0")
    implementation("androidx.media3:media3-session:1.5.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("io.coil-kt:coil-compose:2.7.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
}
```

`android/app/src/main/AndroidManifest.xml`

```xml
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.INTERNET" />
    <uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
    <uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK" />
    <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />

    <application
        android:label="BANU MUSIC"
        android:theme="@style/Theme.Material3.DayNight.NoActionBar"
        android:usesCleartextTraffic="true">
        <activity android:name=".MainActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
        <service
            android:name=".PlayerService"
            android:exported="true"
            android:foregroundServiceType="mediaPlayback">
            <intent-filter>
                <action android:name="androidx.media3.session.MediaSessionService" />
            </intent-filter>
        </service>
    </application>
</manifest>
```

## Pointing the app at your server

`BanuApi.BASE` defaults to `http://10.0.2.2:8080`, which is the emulator's route
to the host machine. On a real phone, set it to your computer's LAN address
(`http://192.168.x.x:8080`) and run the server with `--host 0.0.0.0`.

## Build

```bash
cd android
gradle wrapper --gradle-version 8.10      # once
./gradlew assembleDebug                   # build/android/outputs/apk/debug/
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

## Latency notes

* `OkHttpClient` is a singleton with connection reuse — no handshake per tap.
* ExoPlayer starts on the first `moov`/data bytes; the Rust server answers
  `Range:` requests, so seeking does not re-download.
* Covers are cached by the service worker on web and by Coil on Android.
* `PlayerService` keeps playback alive with a locked screen and reports metadata
  to the lock screen, Bluetooth and Android Auto.

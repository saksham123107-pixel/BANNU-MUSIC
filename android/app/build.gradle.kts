println("BANU: app build script evaluation START")
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.serialization")
    id("org.jetbrains.kotlin.plugin.compose")
}

println("BANU: before android{}")
android {
    namespace = "music.banu"
    compileSdk = 35

    defaultConfig {
        applicationId = "music.banu"
        minSdk = 24
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        resourceConfigurations += listOf("en", "hi")
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    println("BANU: in android{}, before buildFeatures")
    buildFeatures {
        compose = true
    }

    // The APK carries the same catalog + demo audio the Windows app uses, copied
    // in at build time from the repo's data/ and media/ folders — one source of
    // truth, nothing duplicated in git.
    sourceSets["main"].assets.srcDir(layout.buildDirectory.dir("generated/banuAssets"))

    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

println("BANU: before bundleAppData")
/**
 * Copy data/catalog.json → assets/catalog.json and media/demo/*.wav →
 * assets/demo/ so the phone app plays offline with no server.
 */
val bundleAppData by tasks.registering(Copy::class) {
    from(rootProject.file("../data/catalog.json"))
    from(rootProject.file("../media/demo")) { into("demo") }
    into(layout.buildDirectory.dir("generated/banuAssets"))
}

tasks.named("preBuild") { dependsOn(bundleAppData) }

println("BANU: before dependencies{}")
dependencies {
    extra["banuDepsBlockRan"] = true
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")

    val composeBom = platform("androidx.compose:compose-bom:2024.11.00")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")

    // Playback: ExoPlayer + media session (lock screen, Bluetooth, Android Auto)
    implementation("androidx.media3:media3-exoplayer:1.5.1")
    implementation("androidx.media3:media3-session:1.5.1")
    implementation("androidx.media3:media3-ui:1.5.1")

    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    debugImplementation("androidx.compose.ui:ui-tooling")
}

/**
 * CI probe: prints whether the dependencies block ran and what Gradle actually
 * put on the debug compile classpath. `gradle :app:banuProbe` — nothing else.
 */
tasks.register("banuProbe") {
    doLast {
        println("BANU probe: depsBlockRan=${project.findProperty("banuDepsBlockRan")}")
        println("BANU probe: buildFile=${project.buildFile}")
        val cfg = project.configurations.getByName("debugCompileClasspath")
        println("BANU probe: declared=${cfg.dependencies.map { "${it.group}:${it.name}:${it.version}" }}")
        println("BANU probe: files=${cfg.files.size}")
        println("BANU probe: gradleVersion=${project.gradle.gradleVersion}")
    }
}
println("BANU: app build script evaluation END")

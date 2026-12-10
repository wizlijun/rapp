import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Release signing key: RAPP_ANDROID_KEY_PROPS, else ~/.rapp/android-release.properties
// (made by scripts/android-keygen.sh). Read only, never printed.
val releaseKeyProps = System.getenv("RAPP_ANDROID_KEY_PROPS")
    ?: "${System.getProperty("user.home")}/.rapp/android-release.properties"
val releaseKey = Properties().also { p ->
    val f = file(releaseKeyProps)
    if (f.isFile) f.inputStream().use(p::load)
}.takeIf { it.getProperty("storeFile") != null }

android {
    namespace = "com.rapphub.rapp"

    // Speech engine: `rapp.speech=xasr` (default) carries the X-ASR offline engine (the user downloads its model),
    // with Android's system recognizer until then; `rapp.speech=system` builds only the system recognizer.
    val speech = (project.findProperty("rapp.speech") as String?) ?: "xasr"
    sourceSets["main"].kotlin.srcDir(if (speech == "system") "src/system/kotlin" else "src/xasr/kotlin")
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "com.rapphub.rapp"
        minSdk = 34
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    signingConfigs {
        if (releaseKey != null) {
            create("release") {
                storeFile = file(releaseKey.getProperty("storeFile"))
                storePassword = releaseKey.getProperty("storePassword")
                keyAlias = releaseKey.getProperty("keyAlias")
                keyPassword = releaseKey.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            // No fallback to the debug key: debug and release builds must not install over each other.
            signingConfig = signingConfigs.findByName("release")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

dependencies {
    // Profiles only: the web pages' own store (built-in browser spec §16 item 5).
    implementation("androidx.webkit:webkit:1.18.0")
    testImplementation("junit:junit:4.13.2")
}

// Second gate for a direct `flutter build apk --release`: no key, no release build.
gradle.taskGraph.whenReady {
    if (releaseKey == null && allTasks.any { it.name.contains("Release") }) {
        throw GradleException("没有发版密钥：$releaseKeyProps（生成见 scripts/android-keygen.sh）")
    }
}

import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Release signing. CI writes the file from the repository secrets (ANDROID_KEYSTORE_BASE64 /
// ANDROID_KEYSTORE_PASSWORD, alias `erplora`) and it is NOT in git. Without it — a local build —
// the release comes out unsigned instead of breaking the build.
val keystoreProperties = Properties().apply {
    val f = rootProject.file("keystore.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}

/**
 * `versionCode` as `major*1_000_000 + minor*1_000 + patch`.
 *
 * The one Tauri computes on its own is NOT used: Play is a **one-way door** — a published
 * `versionCode` can never be lowered or reused. Upload one with the wrong formula and that number
 * is burnt forever, and this numbering can no longer be applied without gaps.
 */
fun versionCodeFrom(name: String): Int {
    val p = Regex("""^(\d+)\.(\d+)\.(\d+)""").find(name)?.destructured
        ?: return tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
    val (major, minor, patch) = p
    return major.toInt() * 1_000_000 + minor.toInt() * 1_000 + patch.toInt()
}

android {
    compileSdk = 36
    namespace = "com.erplora.app"
    // The NDK the release installs and Tauri builds Rust with. The Gradle plugin does not read
    // NDK_HOME: without its own NDK it neither strips the libraries nor extracts their symbols.
    ndkVersion = "27.1.12297006"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.erplora.app"
        minSdk = 24
        targetSdk = 36
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
        versionCode = versionCodeFrom(versionName!!)
    }
    signingConfigs {
        create("release") {
            keystoreProperties.getProperty("storeFile")?.let {
                storeFile = file(it)
                storePassword = keystoreProperties.getProperty("password")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("password")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
        }
        getByName("release") {
            // Without `keystore.properties` (a local build) it stays unsigned instead of breaking.
            if (keystoreProperties.getProperty("storeFile") != null) {
                signingConfig = signingConfigs.getByName("release")
            }
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
            // Puts the native symbol tables in the App Bundle, so Google Play can name the
            // functions of native crashes and ANRs. The Rust release profile carries no DWARF,
            // so FULL would add nothing.
            ndk {
                debugSymbolLevel = "SYMBOL_TABLE"
            }
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

// Debug builds keep the native symbols for the debugger. A build type has no `packaging` block:
// written inside `getByName("debug")` it is the module's and reaches the release too, which then
// ships unstripped and gets no symbols extracted.
androidComponents {
    onVariants(selector().withBuildType("debug")) { variant ->
        listOf("*/arm64-v8a/*.so", "*/armeabi-v7a/*.so", "*/x86/*.so", "*/x86_64/*.so")
            .forEach { variant.packaging.jniLibs.keepDebugSymbols.add(it) }
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")
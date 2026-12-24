plugins { id("com.android.application") }

val ndk = "29.0.14206865"
/** The version of Octachrome, from the Cargo.toml of the repository; 0.1.1 is code 101. */
val version = Regex("(?m)^version = \"(.+)\"").find(rootDir.resolve("../Cargo.toml").readText())!!.groupValues[1]
val (major, minor, patch) = version.substringBefore("-").split(".").map(String::toInt)
val rustOut = layout.buildDirectory.dir("rustJniLibs")

android {
    namespace = "app.octachrome"
    compileSdk = 37
    ndkVersion = ndk
    defaultConfig {
        applicationId = "app.octachrome"
        minSdk = 33
        targetSdk = 37
        versionCode = major * 10000 + minor * 100 + patch
        versionName = version
        ndk { abiFilters += "arm64-v8a" }
    }
    buildTypes {
        release {
            // The alpha is signed with the development key of the Mac that builds it. A key of its own comes before a
            // stable version, and changing it makes everyone uninstall the old one.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].assets.directories += rootDir.parentFile.resolve("assets/fonts").path
    sourceSets["main"].jniLibs.directories += rustOut.get().asFile.path
}

/** Octachrome itself: crates/octachrome-android, always optimised (the engine is unusable in debug). */
val cargoNdk = tasks.register<Exec>("cargoNdk") {
    workingDir = rootDir.parentFile
    val home = System.getProperty("user.home")
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.sdkDirectory.get().dir("ndk/$ndk").asFile.path)
    environment("PATH", "$home/.cargo/bin:${System.getenv("PATH")}")
    // The C++ runtime goes inside the library, so the APK carries a single one.
    environment("CXXSTDLIB", "c++_static")
    commandLine("$home/.cargo/bin/cargo", "ndk", "-t", "arm64-v8a", "-P", "33", "-o", rustOut.get().asFile.path,
        "build", "--release", "-p", "octachrome-android")
}
tasks.named("preBuild") { dependsOn(cargoNdk) }

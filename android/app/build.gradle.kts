plugins { id("com.android.application") }

val ndk = "29.0.14206865"
val rustOut = layout.buildDirectory.dir("rustJniLibs")

android {
    namespace = "app.octachrome"
    compileSdk = 37
    ndkVersion = ndk
    defaultConfig {
        applicationId = "app.octachrome"
        minSdk = 33
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += "arm64-v8a" }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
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

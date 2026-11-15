plugins { id("com.android.application"); id("org.jetbrains.kotlin.android") }
val requestedAbis = providers.gradleProperty("advhdAbis").orElse("arm64-v8a").get().split(',').map { it.trim() }
require(requestedAbis.isNotEmpty() && requestedAbis.distinct().size == requestedAbis.size &&
    requestedAbis.all { it in setOf("arm64-v8a", "x86_64") }) { "advhdAbis must contain unique arm64-v8a/x86_64 values" }
val movieEnabled = providers.gradleProperty("advhdMovie").orNull == "true"
android {
    namespace = "org.advhd.probe"
    compileSdk = 35
    defaultConfig {
        applicationId = "org.advhd.probe"
        minSdk = 26
        targetSdk = 34
        versionCode = 1
        versionName = "0.1-probe"
        testInstrumentationRunner = "org.advhd.probe.SaveRotationInstrumentation"
        ndk { abiFilters += requestedAbis }
    }
    if (movieEnabled) {
        sourceSets.getByName("main").jniLibs.srcDir(layout.buildDirectory.dir("generated/advhdMovie/jniLibs"))
        sourceSets.getByName("main").assets.srcDir(layout.buildDirectory.dir("generated/advhdMovie/assets"))
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
}
if (movieEnabled) {
    val verifyMovieAbis = tasks.register("verifyMovieAbis") {
        doLast {
            for (abi in requestedAbis) {
                val machine = if (abi == "arm64-v8a") 183 else 62
                val libraries = listOf(file("src/main/jniLibs/$abi/libadvhd_android_probe.so")) +
                    listOf("advhd_movie", "avformat", "avcodec", "avutil", "swscale", "swresample").map {
                        layout.buildDirectory.file("generated/advhdMovie/jniLibs/$abi/lib$it.so").get().asFile
                    }
                for (library in libraries) {
                    check(library.isFile) { "Missing complete $abi runtime/movie library: $library" }
                    val header = library.inputStream().use { it.readNBytes(20) }
                    check(header.size == 20 && header[0] == 127.toByte() && header[1] == 69.toByte() &&
                        header[2] == 76.toByte() && header[3] == 70.toByte() && header[4] == 2.toByte() &&
                        header[5] == 1.toByte() && ((header[18].toInt() and 255) or
                            ((header[19].toInt() and 255) shl 8)) == machine) { "Wrong ELF ABI for $abi: $library" }
                }
            }
            for (notice in listOf("FFmpeg-LGPLv2.1.txt", "FFmpeg-NOTICE.txt")) {
                check(layout.buildDirectory.file("generated/advhdMovie/assets/$notice").get().asFile.isFile) { "Missing movie notice: $notice" }
            }
        }
    }
    tasks.configureEach {
        if (name.startsWith("merge") && name.endsWith("NativeLibs")) dependsOn(verifyMovieAbis)
    }
}

plugins { id("com.android.application"); id("org.jetbrains.kotlin.android") }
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
        ndk { abiFilters += "arm64-v8a" }
    }
    if (providers.gradleProperty("advhdMovie").orNull == "true") {
        sourceSets.getByName("main").jniLibs.srcDir(layout.buildDirectory.dir("generated/advhdMovie/jniLibs"))
        sourceSets.getByName("main").assets.srcDir(layout.buildDirectory.dir("generated/advhdMovie/assets"))
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
}

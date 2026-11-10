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
        ndk { abiFilters += "arm64-v8a" }
    }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
}

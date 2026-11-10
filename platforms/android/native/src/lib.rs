//! Android-only development bridge. No engine logic lives in Kotlin/JNI.
#[cfg(target_os = "android")]
mod bridge;

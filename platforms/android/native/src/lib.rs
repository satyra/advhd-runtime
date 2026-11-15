//! Android-only development bridge. No engine logic lives in Kotlin/JNI.
#[cfg(target_os = "android")]
mod bridge;
#[cfg(any(target_os = "android", test))]
mod choice_history;
#[cfg(any(target_os = "android", test))]
mod frame_pacing;
#[cfg(any(target_os = "android", test))]
mod movie_checkpoint;

#[cfg(any(target_os = "android", test))]
mod replay_journal;

#[cfg(any(target_os = "android", test))]
mod quiet_events;

#[cfg(any(target_os = "android", test))]
mod resource_cache;

#[cfg(target_os = "android")]
mod confirmation_bridge;
#[cfg(target_os = "android")]
mod gallery_bridge;

#[cfg(any(target_os = "android", test))]
mod snapshot_cache;

#[cfg(any(target_os = "android", test))]
mod host_state;

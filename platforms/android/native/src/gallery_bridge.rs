use crate::bridge::{audio_play_event, frame_array, menu_array, throw};
use advhd_probe::gallery_runtime::{GalleryCommand, GalleryPosition, GalleryRuntime};
use jni::{
    objects::{JObject, JString},
    sys::{jfloat, jint, jintArray, jstring},
    JNIEnv,
};
use std::{cell::RefCell, collections::BTreeSet, path::Path};

thread_local! {
 static CURRENT:RefCell<Option<GalleryRuntime>>=const{RefCell::new(None)};
 static POSITION:RefCell<GalleryPosition>=RefCell::new(GalleryPosition::default());
}
fn command_event(command: GalleryCommand) -> String {
    match command {
        GalleryCommand::None => String::new(),
        GalleryCommand::Transition(ms) => format!("E\t{ms}"),
        GalleryCommand::TabFade(ms) => format!("TAB_FADE\t{ms}"),
        GalleryCommand::StartAfter {
            selection,
            permanent_flags,
            stop_fade_ms,
        } => {
            let entry = advhd_probe::StoryEntry::After {
                selection,
                permanent_flags: permanent_flags.into_iter().collect(),
            };
            format!("START\t{}\tsystembgm\t{stop_fade_ms}", entry.encode())
        }
        GalleryCommand::StartScene {
            selection,
            permanent_flags,
            stop_fade_ms,
        } => {
            let entry = advhd_probe::StoryEntry::Scene {
                selection,
                permanent_flags: permanent_flags.into_iter().collect(),
            };
            format!("START\t{}\tsystembgm\t{stop_fade_ms}", entry.encode())
        }
        GalleryCommand::ReturnToEntry {
            music,
            transition_ms,
        } => {
            let mut event = format!("E\t{transition_ms}");
            if let Some(music) = music {
                event.push('\n');
                event.push_str(&audio_play_event(music));
            }
            event
        }
        GalleryCommand::Close {
            restart_title_music,
        } => format!("CLOSE\t{restart_title_music}"),
        GalleryCommand::Quit => "QUIT".into(),
        GalleryCommand::StopBgm { fade_ms } => format!("F\tsystembgm\t{fade_ms}"),
        GalleryCommand::Play(track) => audio_play_event(track),
        GalleryCommand::Enter {
            music,
            stop_fade_ms,
            transition_ms,
        } => format!(
            "E\t{transition_ms}\nF\tbgm\t{stop_fade_ms}\n{}",
            audio_play_event(music)
        ),
    }
}
fn with_gallery<T>(f: impl FnOnce(&mut GalleryRuntime) -> Result<T, String>) -> Result<T, String> {
    CURRENT.with(|state| f(state.borrow_mut().as_mut().ok_or("Gallery is not open")?))
}
fn string_result(env: &mut JNIEnv, result: Result<String, String>) -> jstring {
    match result.and_then(|value| {
        env.new_string(value)
            .map(|v| v.into_raw())
            .map_err(|e| e.to_string())
    }) {
        Ok(value) => value,
        Err(error) => {
            throw(env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryLegacyFlags(
    mut env: JNIEnv,
    _: JObject,
    flags: JString,
    completed: jni::sys::jboolean,
) -> jstring {
    let result = (|| {
        let value: String = env.get_string(&flags).map_err(|e| e.to_string())?.into();
        let mut flags = value
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u16>().map_err(|e| e.to_string()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        advhd_probe::after_gallery::merge_legacy_anna_completion(&mut flags, completed != 0);
        Ok(flags
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(","))
    })();
    string_result(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryHitMasks(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    let result = with_gallery(|g| {
        let mut values = vec![g.presentation.after_hit_masks.len() as i32];
        for (action, bytes, width, height) in &g.presentation.after_hit_masks {
            values.extend([*action, *width as i32, *height as i32]);
            values.extend(bytes.iter().map(|&v| i32::from(v)));
        }
        let array = env
            .new_int_array(values.len() as i32)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &values)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    });
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryOpen(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    flags: JString,
) -> jstring {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let flags: String = env.get_string(&flags).map_err(|e| e.to_string())?.into();
        let flags = flags
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u16>().map_err(|e| e.to_string()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let (gallery, command) =
            GalleryRuntime::open(Path::new(&root), flags, POSITION.with(|p| *p.borrow()))?;
        CURRENT.with(|state| *state.borrow_mut() = Some(gallery));
        let event = command_event(command);
        Ok(event)
    })();
    string_result(&mut env, result)
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryResumeScene(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    flags: JString,
) -> jstring {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let flags: String = env.get_string(&flags).map_err(|e| e.to_string())?.into();
        let flags = flags
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u16>().map_err(|e| e.to_string()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let (gallery, command) =
            GalleryRuntime::resume_scene(Path::new(&root), flags, POSITION.with(|p| *p.borrow()))?;
        CURRENT.with(|state| *state.borrow_mut() = Some(gallery));
        let event = command_event(command);
        Ok(event)
    })();
    string_result(&mut env, result)
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryAction(
    mut env: JNIEnv,
    _: JObject,
    action: jint,
) -> jstring {
    string_result(
        &mut env,
        with_gallery(|g| g.action(action).map(command_event)),
    )
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryPointer(
    mut env: JNIEnv,
    _: JObject,
    kind: jint,
    x: jfloat,
    _y: jfloat,
) -> jstring {
    let result = with_gallery(|g| match kind {
        1 => g.right_release(true),
        2 => g.wheel(x),
        _ => Err(format!("Unknown gallery pointer event {kind}")),
    })
    .map(command_event);
    string_result(&mut env, result)
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryInfo(
    mut env: JNIEnv,
    _: JObject,
) -> jstring {
    string_result(&mut env, with_gallery(|g| Ok(g.info())))
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryFrame(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    match with_gallery(|g| frame_array(&mut env, g.presentation.frame.clone())) {
        Ok(v) => v,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryButtons(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    match with_gallery(|g| menu_array(&mut env, g.presentation.buttons.clone())) {
        Ok(v) => v,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryClose(_: JNIEnv, _: JObject) {
    CURRENT.with(|state| {
        if let Some(gallery) = state.borrow_mut().take() {
            POSITION.with(|p| *p.borrow_mut() = gallery.position());
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryLayers(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    let result = with_gallery(|g| {
        let mut values = vec![g.presentation.layers.len() as i32];
        for group in &g.presentation.layers {
            values.push(group.len() as i32);
            for sprite in group {
                values.extend([
                    sprite.x,
                    sprite.y,
                    sprite.frame.width as i32,
                    sprite.frame.height as i32,
                ]);
                values.extend_from_slice(&sprite.frame.argb);
            }
        }
        let array = env
            .new_int_array(values.len() as i32)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &values)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    });
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeGalleryFadeSample(
    mut env: JNIEnv,
    _: JObject,
    duration: jint,
    elapsed: jint,
) -> jintArray {
    let result = (|| -> Result<_, String> {
        if duration < 0 || elapsed < 0 {
            return Err("Negative gallery animation time".into());
        }
        let value = advhd_probe::gallery_animation::GalleryTabFade {
            duration_ms: duration as u32,
        }
        .sample(elapsed as u32);
        let values = [
            (value.old_content_alpha * 65535.0).round() as i32,
            (value.new_content_alpha * 65535.0).round() as i32,
            (value.new_title_alpha * 65535.0).round() as i32,
            i32::from(value.input_enabled),
        ];
        let array = env.new_int_array(4).map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &values)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(array) => array,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeStoryReturnKind(
    mut env: JNIEnv,
    _: JObject,
    entry: JString,
) -> jint {
    let result = (|| {
        let entry: String = env.get_string(&entry).map_err(|e| e.to_string())?.into();
        Ok::<_, String>(advhd_probe::StoryEntry::parse(&entry)?.return_confirmation_kind())
    })();
    match result {
        Ok(kind) => kind,
        Err(error) => {
            throw(&mut env, error);
            0
        }
    }
}

#[cfg(test)]
mod scene_command_tests {
    use super::*;
    #[test]
    fn scene_launch_retains_unlock_snapshot_and_original_fade() {
        let event = command_event(GalleryCommand::StartScene {
            selection: 18,
            permanent_flags: BTreeSet::from([1100, 1117, 3999]),
            stop_fade_ms: 200,
        });
        assert_eq!(event, "START\tS1:scene:18:1100,1117,3999\tsystembgm\t200");
        let entry = advhd_probe::StoryEntry::parse(event.split('\t').nth(1).unwrap()).unwrap();
        assert_eq!(entry.return_confirmation_kind(), 2);
    }
}

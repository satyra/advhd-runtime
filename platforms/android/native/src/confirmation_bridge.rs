use crate::bridge::{menu_array, throw};
use advhd_probe::lua_confirm::ConfirmationScreen;
use jni::{
    objects::{JObject, JString},
    sys::{jboolean, jint, jintArray, jstring},
    JNIEnv,
};
use std::{cell::RefCell, path::PathBuf};

thread_local! { static CURRENT: RefCell<Option<(PathBuf,ConfirmationScreen)>> = const { RefCell::new(None) }; }

fn with_screen<T>(
    f: impl FnOnce(&mut ConfirmationScreen, &std::path::Path) -> Result<T, String>,
) -> Result<T, String> {
    CURRENT.with(|current| {
        let mut value = current.borrow_mut();
        let (root, screen) = value.as_mut().ok_or("Confirmation is not open")?;
        f(screen, root)
    })
}
fn string(env: &mut JNIEnv, result: Result<String, String>) -> jstring {
    match result.and_then(|s| {
        env.new_string(s)
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    }) {
        Ok(s) => s,
        Err(e) => {
            throw(env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmOpen(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    kind: jint,
    mask: jint,
    skip: jboolean,
    replay: jboolean,
    effect: jint,
) -> jstring {
    let result = (|| {
        let root = PathBuf::from(String::from(
            env.get_string(&root).map_err(|e| e.to_string())?,
        ));
        let screen = ConfirmationScreen::new(
            &root,
            u8::try_from(kind).map_err(|e| e.to_string())?,
            u16::try_from(mask).map_err(|e| e.to_string())?,
            skip != 0,
            replay != 0,
            0,
            f64::from(effect) / 1000.0,
        )?;
        let mut info = format!("{}\t{}", screen.skip, screen.focus_action);
        for e in &screen.effects {
            info.push_str(&format!("\n{}", e.kind));
            for v in e.values {
                info.push_str(&format!("\t{v}"));
            }
        }
        CURRENT.with(|s| *s.borrow_mut() = Some((root, screen)));
        Ok(info)
    })();
    string(&mut env, result)
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmLayers(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    match with_screen(|s, _| {
        let mut values = vec![s.background_parts.len() as i32];
        for part in &s.background_parts {
            values.extend([
                part.frame.width as i32,
                part.frame.height as i32,
                part.x,
                part.y,
            ]);
            values.extend(&part.frame.argb);
        }
        let array = env
            .new_int_array(values.len() as i32)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &values)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    }) {
        Ok(v) => v,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmButtons(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    match with_screen(|s, _| menu_array(&mut env, s.buttons.clone())) {
        Ok(v) => v,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmKey(
    mut env: JNIEnv,
    _: JObject,
    key: JString,
    selected_action: jint,
) -> jintArray {
    let result = (|| {
        let key = String::from(env.get_string(&key).map_err(|e| e.to_string())?);
        let update = with_screen(|s, _| s.key(&key, selected_action, true))?;
        let values = [update.focus_action, update.activate_action.unwrap_or(0)];
        let array = env.new_int_array(2).map_err(|e| e.to_string())?;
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
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmAction(
    mut env: JNIEnv,
    _: JObject,
    action: jint,
) -> jstring {
    let result = with_screen(|s, root| {
        let u = s.action(root, action)?;
        Ok(format!(
            "{}\t{}\t{}",
            u.decision
                .map(|v| if v { "yes" } else { "no" })
                .unwrap_or("open"),
            u.confirm_mask,
            u.system_sound.unwrap_or_default()
        ))
    });
    string(&mut env, result)
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeConfirmClose(_: JNIEnv, _: JObject) {
    CURRENT.with(|s| *s.borrow_mut() = None);
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeTextStyle(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) -> jintArray {
    let result = (|| {
        let root = PathBuf::from(String::from(
            env.get_string(&root).map_err(|e| e.to_string())?,
        ));
        let style = advhd_probe::lua_text_style::original_text_style(&root, 0)?;
        let values = [
            style.normal_rgba.rotate_right(8) as i32,
            style.already_rgba.rotate_right(8) as i32,
            style.normal_edge_rgba.rotate_right(8) as i32,
            style.already_edge_rgba.rotate_right(8) as i32,
            style.message_frame as i32,
            style.name_frame as i32,
            style.message_size as i32,
        ];
        let array = env
            .new_int_array(values.len() as i32)
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &values)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(a) => a,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}

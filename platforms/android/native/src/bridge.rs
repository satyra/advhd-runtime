use jni::{
    objects::{JObject, JString},
    sys::{jintArray, jlong, jstring},
    JNIEnv,
};
use std::{
    path::Path,
    sync::{
        mpsc::{self, Receiver, Sender, TryRecvError},
        Mutex, OnceLock,
    },
};

enum Input {
    Advance(u64),
    Cancel,
}
struct Session {
    input: Sender<Input>,
    events: Receiver<(String, Option<advhd_probe::Frame>)>,
    frame: Option<advhd_probe::Frame>,
}
static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
fn session() -> &'static Mutex<Option<Session>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

fn start(root: String) -> Result<(), String> {
    let mut current = session().lock().map_err(|e| e.to_string())?;
    if current.is_some() {
        return Err("Session already running; close this activity before restarting".into());
    }
    for name in [
        "AdvHD.cmv",
        "Chip1.arc",
        "Chip2.arc",
        "Chip3.arc",
        "Chip4.arc",
        "Chip7.arc",
        "Rio.arc",
        "Bgm.arc",
        "Se.arc",
        "Voice.arc",
    ] {
        if !Path::new(&root).join(name).is_file() {
            return Err(format!("Missing {name} in {root}"));
        }
    }
    let (tx, input) = mpsc::channel();
    let (events, rx) = mpsc::channel();
    std::thread::spawn(move || {
        // Assertions belong to the shared regression probe. Catch only at this
        // development worker boundary, and expose failures to the UI explicitly.
        let result = std::panic::catch_unwind(|| {
            advhd_probe::run_opening_scene_probe_with_audio(
                &advhd_probe::OpeningFiles::sample_directory(Path::new(&root)),
                advhd_probe::ProbeScope::through_courtyard(),
                |text, wait, can_continue, frame| {
                    let body = String::from_utf16(&text.markup.text).expect("validated text");
                    if events
                        .send((
                            format!("T\t{}\t{}\t{}\t{body}", wait.id, wait.next_pc, can_continue),
                            Some(frame),
                        ))
                        .is_err()
                    {
                        return false;
                    }
                    if !can_continue {
                        return false;
                    }
                    loop {
                        match input.recv() {
                            Ok(Input::Advance(id)) if id == wait.id => return true,
                            Ok(Input::Advance(_)) => continue,
                            Ok(Input::Cancel) | Err(_) => return false,
                        }
                    }
                },
                |bgm| {
                    let event = match bgm {
                        advhd_probe::AudioEvent::Play(track) => format!(
                            "A\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            track.slot,
                            track.archive,
                            track.offset,
                            track.length,
                            track.looping,
                            track.base_volume,
                            track.fade_in_ticks,
                            track.delay_ticks
                        ),
                        advhd_probe::AudioEvent::Stop { slot, fade_ticks } => {
                            format!("F\t{slot}\t{fade_ticks}")
                        }
                        advhd_probe::AudioEvent::ArchivedText { text } => format!("H\t{text}"),
                        advhd_probe::AudioEvent::Speaker { name } => format!("N\t{name}"),
                    };
                    let _ = events.send((event, None));
                },
            )
        });
        let outcome = match result {
            Ok(true) => "D\t已到达第五十四句".into(),
            Ok(false) => "D\t已停止".into(),
            Err(error) => format!(
                "E\tProbe failed: {}",
                error
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| error.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic")
            ),
        };
        // Activity closure intentionally drops the receiver.
        let _ = events.send((outcome, None));
    });
    *current = Some(Session {
        input: tx,
        events: rx,
        frame: None,
    });
    Ok(())
}

fn throw(env: &mut JNIEnv<'_>, message: String) {
    // If allocating the Java exception fails, JNI already leaves an exception
    // pending. Never unwind through the JNI ABI.
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeStart(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
) {
    let result = env
        .get_string(&root)
        .map(String::from)
        .map_err(|e| e.to_string())
        .and_then(start);
    if let Err(e) = result {
        throw(&mut env, e);
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativePoll(
    mut env: JNIEnv,
    _: JObject,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let mut current = session().lock().map_err(|e| e.to_string())?;
        let Some(s) = current.as_mut() else {
            return Ok(String::new());
        };
        match s.events.try_recv() {
            Ok((event, frame)) => {
                s.frame = frame;
                Ok(event)
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => Ok(String::new()),
        }
    })();
    match result.and_then(|s| {
        env.new_string(s)
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    }) {
        Ok(s) => s,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
/// Consume the frame paired with the most recent text event. Header: width,
/// height; remaining integers are opaque ARGB. No commercial resources in APK.
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeTakeFrame(
    mut env: JNIEnv,
    _: JObject,
) -> jintArray {
    let result = (|| -> Result<jintArray, String> {
        let frame = session()
            .lock()
            .map_err(|e| e.to_string())?
            .as_mut()
            .ok_or("No session")?
            .frame
            .take()
            .ok_or("No frame for event")?;
        let len = i32::try_from(frame.argb.len() + 2).map_err(|e| e.to_string())?;
        let array = env.new_int_array(len).map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 0, &[frame.width as i32, frame.height as i32])
            .map_err(|e| e.to_string())?;
        env.set_int_array_region(&array, 2, &frame.argb)
            .map_err(|e| e.to_string())?;
        Ok(array.into_raw())
    })();
    match result {
        Ok(array) => array,
        Err(e) => {
            throw(&mut env, e);
            std::ptr::null_mut()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeAdvance(
    mut env: JNIEnv,
    _: JObject,
    id: jlong,
) {
    let result = (|| -> Result<(), String> {
        let id = u64::try_from(id).map_err(|e| e.to_string())?;
        let current = session().lock().map_err(|e| e.to_string())?;
        current
            .as_ref()
            .ok_or("No session")?
            .input
            .send(Input::Advance(id))
            .map_err(|e| e.to_string())
    })();
    if let Err(e) = result {
        throw(&mut env, e);
    }
}
#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeStop(mut env: JNIEnv, _: JObject) {
    match session().lock() {
        Ok(mut current) => {
            if let Some(s) = current.take() {
                let _ = s.input.send(Input::Cancel);
            }
        }
        Err(e) => throw(&mut env, e.to_string()),
    }
}

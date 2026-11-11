use jni::{
    objects::{JIntArray, JObject, JString},
    sys::{jboolean, jint, jintArray, jlong, jstring},
    JNIEnv,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::Path,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

enum Input {
    Advance(u64),
    Choice(usize, u16),
    Foreground(bool),
    Movie(Result<Option<advhd_probe::Frame>, String>),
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

fn parse_replay_choices(choices: &str) -> Result<VecDeque<(String, usize, u16)>, &'static str> {
    choices
        .lines()
        // Android's XML preference serializer can indent after the trailing
        // newline in checkpoints written by older releases.
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.split(':');
            match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(script), Some(pc), Some(id), None) => {
                    let pc = pc.parse::<usize>().map_err(|_| "invalid saved choice PC")?;
                    let id = id.parse::<u16>().map_err(|_| "invalid saved choice ID")?;
                    Ok((script.to_owned(), pc, id))
                }
                _ => Err("invalid saved choice record"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_choices_survive_android_xml_whitespace() {
        let expected = VecDeque::from([("CO_11_SELECT".to_owned(), 169, 1)]);
        for encoded in ["CO_11_SELECT:169:1", "CO_11_SELECT:169:1\n    "] {
            assert_eq!(parse_replay_choices(encoded), Ok(expected.clone()));
        }
        assert!(parse_replay_choices("").unwrap().is_empty());
        assert_eq!(
            parse_replay_choices("CO_11_SELECT:169:1\ninvalid"),
            Err("invalid saved choice record")
        );
    }
}

fn start(
    root: String,
    restore_script: String,
    restore_to: jint,
    choices: String,
    initially_foreground: bool,
) -> Result<(), String> {
    let replay_choices = parse_replay_choices(&choices)?;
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
    // Backpressure keeps full-resolution frames bounded if UI polling falls behind.
    let (events, rx) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        // Assertions belong to the shared regression probe. Catch only at this
        // development worker boundary, and expose failures to the UI explicitly.
        // Android restores via script replay and does not retain decoded scenes in history.
        let has_movie = Path::new(&root).join("OP.cmv").is_file();
        let scope = advhd_probe::ProbeScope {
            retain_history_checkpoints: false,
            transferred_text_limit: has_movie.then_some(8344),
            extended_stop: if has_movie { 0x35b36 } else { 0x359d1 },
            ..advhd_probe::ProbeScope::through_composited_transitions()
        };
        let end_pc = Cell::new(scope.extended_stop);
        let foreground = Cell::new(initially_foreground);
        let replaying = Cell::new(restore_to > 0);
        let replay_choices = RefCell::new(replay_choices);
        let deferred_advance = Cell::new(None);
        let parallel_text_id = Cell::new(None);
        let mut captured = None;
        let mut masked_transition = None;
        let mut captured_transition = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            advhd_probe::run_opening_scene_probe_with_lazy_frames(
                &advhd_probe::OpeningFiles::sample_directory(Path::new(&root)),
                scope,
                |text, wait, can_continue, render| {
                    let script =
                        String::from_utf16(&text.script).expect("validated script identity");
                    if wait.next_pc == restore_to as usize && script == restore_script {
                        assert!(replay_choices.borrow().is_empty(), "unused saved choices");
                        replaying.set(false);
                    }
                    if !replaying.get()
                        && !text.markup.x_spans.is_empty()
                        && events
                            .send((
                                format!("S\tPC {} XS {:?}", wait.from, text.markup.x_spans),
                                None,
                            ))
                            .is_err()
                    {
                        return false;
                    }
                    let parallel_text = parallel_text_id.get() == Some(wait.id);
                    let body = String::from_utf16(&text.markup.text).expect("validated text");
                    if events
                        .send((
                            format!(
                                "T\t{}\t{}\t{}\t{script}\t{parallel_text}\t{body}",
                                wait.id, wait.next_pc, can_continue
                            ),
                            (!replaying.get()).then(render),
                        ))
                        .is_err()
                    {
                        return false;
                    }
                    if !can_continue {
                        end_pc.set(wait.next_pc);
                        return false;
                    }
                    if parallel_text {
                        return true;
                    }
                    loop {
                        match input.recv() {
                            Ok(Input::Advance(id)) if id == wait.id => return true,
                            Ok(Input::Advance(_) | Input::Choice(..) | Input::Movie(_)) => continue,
                            Ok(Input::Foreground(value)) => foreground.set(value),
                            Ok(Input::Cancel) | Err(_) => return false,
                        }
                    }
                },
                |bgm| {
                    let event = match bgm {
                        advhd_probe::AudioEvent::Play(track) => audio_play_event(track),
                        advhd_probe::AudioEvent::Stop { slot, fade_ticks } => {
                            format!("F\t{slot}\t{fade_ticks}")
                        }
                        advhd_probe::AudioEvent::ArchivedText { text } => format!("H\t{text}"),
                        advhd_probe::AudioEvent::Speaker { name } => format!("N\t{name}"),
                    };
                    let _ = events.send((event, None));
                },
                |update| {
                    if replaying.get()
                        && !matches!(
                            &update,
                            advhd_probe::SceneUpdate::MoviePrepare { .. }
                                | advhd_probe::SceneUpdate::MoviePlay { .. }
                                | advhd_probe::SceneUpdate::Choice { .. }
                                | advhd_probe::SceneUpdate::ShortcutRestrictions { .. }
                                | advhd_probe::SceneUpdate::ParallelTextVisible { .. }
                                | advhd_probe::SceneUpdate::PollParallelText { .. }
                                | advhd_probe::SceneUpdate::ClearTextHistory
                        )
                    {
                        return true;
                    }
                    match update {
                        advhd_probe::SceneUpdate::Capture { render } => {
                            let frame = render();
                            captured = Some(frame.clone());
                            events.send(("C".into(), Some(frame))).is_ok()
                        }
                        advhd_probe::SceneUpdate::Picture { pc, fade, render } => {
                            let (duration, delay) = fade
                                .map(|fade| (fade.duration_ticks, fade.delay_ticks))
                                .unwrap_or_default();
                            events
                                .send((format!("V\t{pc}\t{duration}\t{delay}"), Some(render())))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::Motion { pc, render } => {
                            events.send((format!("M\t{pc}"), Some(render()))).is_ok()
                        }
                        advhd_probe::SceneUpdate::MaskedStart {
                            pc,
                            effect,
                            mask,
                            render,
                        } => {
                            let previous =
                                captured.take().expect("masked transition requires capture");
                            assert_eq!(
                                (mask.width(), mask.height()),
                                (previous.width, previous.height)
                            );
                            let mask_red = mask
                                .rgba()
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|pixel| pixel[0])
                                .collect::<Vec<_>>();
                            let initial = previous.clone();
                            masked_transition = Some((effect, previous, render(), mask_red));
                            events
                                .send((format!("V\t{pc}\t0\t0"), Some(initial)))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::MaskedProgress {
                            pc,
                            progress,
                            complete,
                            target,
                        } => {
                            if let Some(render) = target {
                                masked_transition
                                    .as_mut()
                                    .expect("masked transition started")
                                    .2 = render();
                            }
                            let frame = if complete {
                                masked_transition
                                    .take()
                                    .expect("masked transition started")
                                    .2
                            } else {
                                let (effect, previous, next, mask) = masked_transition
                                    .as_ref()
                                    .expect("masked transition started");
                                previous.compose_masked_transition(next, mask, *effect, progress)
                            };
                            events.send((format!("M\t{pc}"), Some(frame))).is_ok()
                        }
                        advhd_probe::SceneUpdate::CapturedTransitionStart {
                            pc,
                            effect,
                            render,
                        } => {
                            let previous = captured.take().expect("transition requires capture");
                            let next = render();
                            let initial = previous.compose_transition(&next, effect, 0.0);
                            captured_transition = Some((effect, previous, next));
                            events
                                .send((format!("V\t{pc}\t0\t0"), Some(initial)))
                                .is_ok()
                        }
                        advhd_probe::SceneUpdate::CapturedTransitionProgress {
                            pc,
                            progress,
                            complete,
                            target,
                        } => {
                            if let Some(render) = target {
                                captured_transition
                                    .as_mut()
                                    .expect("captured transition started")
                                    .2 = render();
                            }
                            let frame = if complete {
                                captured_transition
                                    .take()
                                    .expect("captured transition started")
                                    .2
                            } else {
                                let (effect, previous, next) = captured_transition
                                    .as_ref()
                                    .expect("captured transition started");
                                previous.compose_transition(next, *effect, progress)
                            };
                            events.send((format!("M\t{pc}"), Some(frame))).is_ok()
                        }
                        advhd_probe::SceneUpdate::ParallelTextVisible { id } => {
                            parallel_text_id.set(Some(id));
                            true
                        }
                        advhd_probe::SceneUpdate::PollParallelText { id, advance } => {
                            loop {
                                match input.try_recv() {
                                    Ok(Input::Advance(value)) => deferred_advance.set(Some(value)),
                                    Ok(Input::Foreground(value)) => foreground.set(value),
                                    Ok(Input::Movie(_) | Input::Choice(..)) => {}
                                    Ok(Input::Cancel) | Err(TryRecvError::Disconnected) => {
                                        return false
                                    }
                                    Err(TryRecvError::Empty) => break,
                                }
                            }
                            *advance = deferred_advance.take() == Some(id);
                            if *advance {
                                parallel_text_id.set(None);
                            }
                            true
                        }
                        advhd_probe::SceneUpdate::ShortcutRestrictions {
                            gestures_disabled,
                            data_disabled,
                        } => events
                            .send((format!("G\t{gestures_disabled}\t{data_disabled}"), None))
                            .is_ok(),
                        advhd_probe::SceneUpdate::Choice {
                            script,
                            pc,
                            options,
                            selection,
                        } => {
                            if replaying.get() {
                                let (saved_script, saved_pc, id) = replay_choices
                                    .borrow_mut()
                                    .pop_front()
                                    .expect("missing route choice in checkpoint");
                                assert_eq!((saved_script.as_str(), saved_pc), (script, pc));
                                *selection = Some(id);
                                return true;
                            }
                            use std::fmt::Write;
                            let mut message = format!("K\t{script}\t{pc}");
                            for (id, label) in options {
                                assert!(!label.contains('\t'), "unverified choice label");
                                write!(&mut message, "\t{id}\t{label}").unwrap();
                            }
                            if events.send((message, None)).is_err() {
                                return false;
                            }
                            loop {
                                match input.recv() {
                                    Ok(Input::Choice(received, id))
                                        if received == pc
                                            && options.iter().any(|(option, _)| *option == id) =>
                                    {
                                        *selection = Some(id);
                                        return true;
                                    }
                                    Ok(Input::Foreground(value)) => foreground.set(value),
                                    Ok(Input::Advance(_) | Input::Choice(..) | Input::Movie(_)) => {
                                    }
                                    Ok(Input::Cancel) | Err(_) => return false,
                                }
                            }
                        }
                        advhd_probe::SceneUpdate::MoviePrepare { resource } => {
                            if events.send((format!("Q\t{resource}"), None)).is_err() {
                                return false;
                            }
                            match wait_movie(&input, &foreground) {
                                Some(Ok(None)) => true,
                                Some(Err(error)) => panic!("{error}"),
                                None => false,
                                _ => unreachable!("movie preparation has no frame"),
                            }
                        }
                        advhd_probe::SceneUpdate::MoviePlay { pc, mode, last } => {
                            if events
                                .send((format!("U\t{pc}\t{mode}\t{}", replaying.get()), None))
                                .is_err()
                            {
                                return false;
                            }
                            match wait_movie(&input, &foreground) {
                                Some(Ok(frame)) => {
                                    *last = frame;
                                    true
                                }
                                Some(Err(error)) => panic!("{error}"),
                                None => false,
                            }
                        }
                        advhd_probe::SceneUpdate::ClearDialogue => {
                            events.send(("J".into(), None)).is_ok()
                        }
                        advhd_probe::SceneUpdate::ClearTextHistory => {
                            events.send(("I".into(), None)).is_ok()
                        }
                        advhd_probe::SceneUpdate::TitleMenu {
                            completed_anna,
                            frame,
                        } => events
                            .send((format!("R\t{completed_anna}"), Some(frame)))
                            .is_ok(),
                        advhd_probe::SceneUpdate::Tick(delta) => {
                            wait_scene_tick(&input, &foreground, &deferred_advance, delta)
                        }
                    }
                },
            )
        }));
        let outcome = match result {
            Ok(true) => format!("D\t已到达 PC{}", end_pc.get()),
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

fn wait_scene_tick(
    input: &Receiver<Input>,
    foreground: &Cell<bool>,
    deferred_advance: &Cell<Option<u64>>,
    ticks: u32,
) -> bool {
    let mut remaining = Duration::from_millis(u64::from(ticks));
    loop {
        let message = if foreground.get() {
            let started = Instant::now();
            let result = input.recv_timeout(remaining);
            remaining = remaining.saturating_sub(started.elapsed());
            match result {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        } else {
            match input.recv() {
                Ok(message) => message,
                Err(_) => return false,
            }
        };
        match message {
            Input::Cancel => return false,
            Input::Foreground(value) => foreground.set(value),
            Input::Advance(id) => deferred_advance.set(Some(id)),
            Input::Movie(_) | Input::Choice(..) => {}
        }
    }
}

fn wait_movie(
    input: &Receiver<Input>,
    foreground: &Cell<bool>,
) -> Option<Result<Option<advhd_probe::Frame>, String>> {
    loop {
        match input.recv().ok()? {
            Input::Movie(result) => return Some(result),
            Input::Foreground(value) => foreground.set(value),
            Input::Advance(_) | Input::Choice(..) => {}
            Input::Cancel => return None,
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeMovieResult(
    mut env: JNIEnv,
    _: JObject,
    pixels: JIntArray,
    error: JString,
) {
    let result = (|| -> Result<Option<advhd_probe::Frame>, String> {
        if !error.is_null() {
            return Err(env
                .get_string(&error)
                .map(String::from)
                .map_err(|e| e.to_string())?);
        }
        if pixels.is_null() {
            return Ok(None);
        }
        let length = env.get_array_length(&pixels).map_err(|e| e.to_string())?;
        if length != 1280 * 720 {
            return Err(format!("invalid movie frame size {length}"));
        }
        let mut argb = vec![0; length as usize];
        env.get_int_array_region(&pixels, 0, &mut argb)
            .map_err(|e| e.to_string())?;
        Ok(Some(advhd_probe::Frame {
            width: 1280,
            height: 720,
            argb,
        }))
    })();
    if let Ok(current) = session().lock() {
        if let Some(session) = &*current {
            let _ = session.input.send(Input::Movie(result));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeForeground(
    _: JNIEnv,
    _: JObject,
    foreground: jboolean,
) {
    if let Ok(current) = session().lock() {
        if let Some(session) = &*current {
            let _ = session.input.send(Input::Foreground(foreground != 0));
        }
    }
}

fn audio_play_event(track: advhd_probe::AudioPlayback) -> String {
    format!(
        "A\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        track.slot,
        track.archive,
        track.offset,
        track.length,
        track.repeats,
        track.base_volume,
        track.fade_in_ticks,
        track.delay_ticks
    )
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSystemSound(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    cue: JString,
) -> jstring {
    let result = (|| -> Result<jstring, String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let cue = String::from(env.get_string(&cue).map_err(|e| e.to_string())?);
        let track = advhd_probe::opening_system_sound(Path::new(&root), &cue)?;
        env.new_string(audio_play_event(track))
            .map(|s| s.into_raw())
            .map_err(|e| e.to_string())
    })();
    match result {
        Ok(value) => value,
        Err(error) => {
            throw(&mut env, error);
            std::ptr::null_mut()
        }
    }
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
    restore_script: JString,
    restore_to: jint,
    choices: JString,
    foreground: jboolean,
) {
    let result = (|| -> Result<(), String> {
        let root = String::from(env.get_string(&root).map_err(|e| e.to_string())?);
        let script = String::from(env.get_string(&restore_script).map_err(|e| e.to_string())?);
        let choices = String::from(env.get_string(&choices).map_err(|e| e.to_string())?);
        start(root, script, restore_to, choices, foreground != 0)
    })();
    if let Err(e) = result {
        throw(&mut env, e);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeChoose(
    _: JNIEnv,
    _: JObject,
    pc: jint,
    id: jint,
) {
    if let (Ok(pc), Ok(id), Ok(current)) =
        (usize::try_from(pc), u16::try_from(id), session().lock())
    {
        if let Some(session) = current.as_ref() {
            let _ = session.input.send(Input::Choice(pc, id));
        }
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
/// Consume the frame paired with the most recent visual or text event. Header: width,
/// height; remaining integers are ARGB. No commercial resources in APK.
fn frame_array(env: &mut JNIEnv, frame: advhd_probe::Frame) -> Result<jintArray, String> {
    let len = i32::try_from(frame.argb.len() + 2).map_err(|e| e.to_string())?;
    let array = env.new_int_array(len).map_err(|e| e.to_string())?;
    env.set_int_array_region(&array, 0, &[frame.width as i32, frame.height as i32])
        .map_err(|e| e.to_string())?;
    env.set_int_array_region(&array, 2, &frame.argb)
        .map_err(|e| e.to_string())?;
    Ok(array.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_org_advhd_probe_MainActivity_nativeSystemArtwork(
    mut env: JNIEnv,
    _: JObject,
    root: JString,
    title: jboolean,
) -> jintArray {
    let result = (|| {
        let root: String = env.get_string(&root).map_err(|e| e.to_string())?.into();
        let frame = if title == 0 {
            advhd_probe::opening_message_background(Path::new(&root))
        } else {
            advhd_probe::opening_title_background(Path::new(&root))
        }?;
        frame_array(&mut env, frame)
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
        frame_array(&mut env, frame)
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

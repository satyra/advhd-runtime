use advhd_archive::WillV2Archive;
use advhd_probe::{OpeningFiles, ProbeScope, SceneUpdate};
use advhd_script::Footer8Envelope;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
};

struct Fixture(PathBuf);

fn timer_create(name: &[u8], seconds: f32) -> Vec<u8> {
    let mut bytes = vec![0x11];
    bytes.extend(name);
    bytes.extend([0, 0]);
    bytes.extend(seconds.to_le_bytes());
    bytes
}

fn timer_wait(name: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x12];
    bytes.extend(name);
    bytes.extend([0, 0, 0]);
    bytes
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_file(self.0.join("AdvHD.cmv")).unwrap();
        fs::remove_file(self.0.join("Rio.arc")).unwrap();
        fs::remove_dir(&self.0).unwrap();
    }
}

fn fixture(autoremove: bool) -> (OpeningFiles, Fixture, usize) {
    fixture_variant(autoremove, TimerFixture::None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimerFixture {
    None,
    BeforeText,
    DuringText,
}

fn fixture_variant(autoremove: bool, timer: TimerFixture) -> (OpeningFiles, Fixture, usize) {
    let timers = timer != TimerFixture::None;
    let mut files = OpeningFiles::from_env();
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body: Vec<_> = Footer8Envelope::split_raw(entry.raw_payload())
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    assert_eq!(body[0x27b], 0x52);
    body[0x27b..0x29c].fill(0);
    body[0x27b] = 0x06;
    body[0x27c..0x280].copy_from_slice(&0x4e8u32.to_le_bytes());
    let mut playback = b"\x52st02\0st02_ANIME\0".to_vec();
    playback.extend(2.0f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0.0f32.to_le_bytes());
    playback.push(2);
    playback.extend(if autoremove {
        &b"AUTOREMOVE\0\x19\x06"[..]
    } else if timers {
        &b"CALLBACK_TEST\0\x19"[..]
    } else {
        &b"CALLBACK_TEST\0\x19\x06"[..]
    });
    if timers {
        if timer == TimerFixture::BeforeText {
            playback.extend(timer_create(b"old", 3.0));
            playback.extend(timer_wait(b"old"));
        }
        playback.push(0x06);
    }
    playback.extend(0x8acu32.to_le_bytes());
    assert!(playback.len() <= 0x548 - 0x4e8);
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    for (out, value) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = value.rotate_left(2);
    }

    let mut callback = Vec::new();
    if timers {
        callback.extend(timer_create(b"new", 2.0));
        callback.extend(timer_wait(b"new"));
    }
    callback.push(0x14);
    callback.extend(0u32.to_le_bytes());
    callback.extend(b"char\0Callback%K%P\0\0");
    let callback_wait_pc = callback.len();
    callback.push(0x05);
    let mut callback_payload: Vec<_> = callback.iter().map(|b| b.rotate_left(2)).collect();
    callback_payload.extend([0; 8]); // Constructed envelope, not an inferred commercial footer.
    let original_calls = fs::read(&files.calls).unwrap();
    let calls = WillV2Archive::parse(&original_calls).unwrap();
    let mut entries: Vec<_> = calls
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    assert!(!entries
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("CALLBACK_TEST.ws2")));
    entries.push(("CALLBACK_TEST.ws2".to_owned(), callback_payload));
    let mut index = Vec::new();
    let mut payload: Vec<u8> = Vec::new();
    for (name, bytes) in &entries {
        index.extend(u32::try_from(bytes.len()).unwrap().to_le_bytes());
        index.extend(u32::try_from(payload.len()).unwrap().to_le_bytes());
        for unit in name.encode_utf16().chain([0]) {
            index.extend(unit.to_le_bytes());
        }
        payload.extend(bytes);
    }
    let mut repacked = Vec::new();
    repacked.extend(u32::try_from(entries.len()).unwrap().to_le_bytes());
    repacked.extend(u32::try_from(index.len()).unwrap().to_le_bytes());
    repacked.extend(index);
    repacked.extend(payload);
    let dir = std::env::temp_dir().join(format!(
        "advhd-callback-{}-{autoremove}-{timer:?}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("AdvHD.cmv"), &bytes).unwrap();
    fs::write(dir.join("Rio.arc"), &repacked).unwrap();
    if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let output = PathBuf::from(output);
        fs::write(
            output.join(if autoremove {
                "round92-autoremove-opening.arc"
            } else if timer == TimerFixture::DuringText {
                "round93-text-timer-opening.arc"
            } else if timers {
                "round93-timer-opening.arc"
            } else {
                "round92-callback-opening.arc"
            }),
            bytes,
        )
        .unwrap();
        fs::write(
            output.join(if autoremove {
                "round92-autoremove-calls.arc"
            } else if timer == TimerFixture::DuringText {
                "round93-text-timer-calls.arc"
            } else if timers {
                "round93-timer-calls.arc"
            } else {
                "round92-callback-calls.arc"
            }),
            repacked,
        )
        .unwrap();
    }
    files.opening = dir.join("AdvHD.cmv");
    files.calls = dir.join("Rio.arc");
    (files, Fixture(dir), callback_wait_pc)
}

#[test]
#[ignore = "constructed callback script using licensed original archives"]
fn pna_callback_text_consumes_two_waits_then_returns_to_original_story() {
    let (files, _fixture, callback_pc) = fixture(false);
    let stage = Cell::new(0);
    let inputs = Cell::new(0);
    let ticks = Cell::new(0);
    let rearmed = RefCell::new(None);
    let checkpoint_allowed = Cell::new(true);
    let autosave_seen = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            let script = String::from_utf16(&text.script).unwrap();
            match stage.get() {
                0 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    stage.set(1);
                }
                1 => {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CALLBACK_TEST", callback_pc)
                    );
                    assert_eq!(String::from_utf16(&text.markup.text).unwrap(), "Callback");
                    assert!(!checkpoint_allowed.get());
                    stage.set(2);
                }
                2 => {
                    assert_eq!(inputs.get(), 2);
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2323));
                    stage.set(3);
                    return false;
                }
                _ => panic!("unexpected text page"),
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::PollParallelText { id, advance } => {
                    *advance = stage.get() == 2;
                    if *advance {
                        inputs.set(inputs.get() + 1);
                        if inputs.get() == 2 {
                            assert_eq!(Some(id), *rearmed.borrow());
                        }
                        assert!(inputs.get() <= 2);
                    }
                }
                SceneUpdate::Tick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 256, "callback did not execute");
                }
                SceneUpdate::TextWaitRemaining { id, clear_page, .. } => {
                    assert_eq!(inputs.get(), 1);
                    assert!(clear_page);
                    assert!(rearmed.replace(Some(id)).is_none());
                }
                SceneUpdate::CheckpointAvailability(value) => checkpoint_allowed.set(value),
                SceneUpdate::AutoSave { .. } => {
                    assert!(!checkpoint_allowed.get(), "callback registration must disable persistence before the next autosave marker");
                    autosave_seen.set(true);
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 3);
    assert_eq!(inputs.get(), 2);
    assert!(rearmed.borrow().is_some());
    assert!(autosave_seen.get());
    println!("PNA callback dispatched after {} idle ticks: original PC2278 -> CALLBACK_TEST PC{callback_pc}; first Advance cleared current P page/rearmed a new token, second returned to CO_01 PC2323; legacy PC-only checkpoints explicitly disabled; host journal restoration is tested separately.",ticks.get());
}

#[test]
#[ignore = "constructed AUTOREMOVE script using licensed original archives"]
fn pna_autoremove_clears_its_layer_without_consuming_the_text_wait() {
    let (files, _fixture, _) = fixture(true);
    let held = Cell::new(false);
    let cleared = Cell::new(false);
    let continued = Cell::new(false);
    let ticks = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
            if held.get() {
                assert!(cleared.get());
                assert_eq!(wait.next_pc, 2323);
                continued.set(true);
                return false;
            }
            assert_eq!(wait.next_pc, 2278);
            held.set(true);
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::PollParallelText { advance, .. } => *advance = cleared.get(),
                SceneUpdate::Motion { render, .. } if held.get() => {
                    assert!(render().argb.iter().all(|&p| p == 0xff000000u32 as i32));
                    assert!(!cleared.replace(true), "AUTOREMOVE repeated");
                }
                SceneUpdate::Tick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 256);
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("AUTOREMOVE must not create another text wait")
                }
                _ => {}
            }
            true
        }
    ));
    assert!(cleared.get() && continued.get());
    println!("AUTOREMOVE after {} ticks removed the original PNA layer to opaque black, preserved PC2278/input, then one click continued to CO_01 PC2323.", ticks.get());
}

#[test]
#[ignore = "constructed timer callback script using licensed original archives"]
fn pna_callback_interrupts_old_timer_and_new_timer_yields_before_first_story_text() {
    let (files, _fixture, callback_pc) = fixture_variant(false, TimerFixture::BeforeText);
    let stage = Cell::new(0);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0);
    let callback_tick = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            let script = String::from_utf16(&text.script).unwrap();
            match stage.get() {
                0 => {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CALLBACK_TEST", callback_pc)
                    );
                    assert_eq!(String::from_utf16(&text.markup.text).unwrap(), "Callback");
                    assert!(
                        (249..=252).contains(&ticks.get()),
                        "callback text arrived at tick {}",
                        ticks.get()
                    );
                    callback_tick.set(ticks.get());
                    stage.set(1);
                }
                1 => {
                    assert_eq!(inputs.get(), 1);
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    stage.set(2);
                    return false;
                }
                _ => panic!("unexpected text page"),
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = stage.get() == 1;
                    if *advance {
                        inputs.set(inputs.get() + 1);
                    }
                    assert!(inputs.get() <= 1);
                }
                SceneUpdate::Tick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 320, "timer callback did not reach text");
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("timer fixture has only one text registration")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 2);
    assert_eq!(inputs.get(), 1);
    println!("PNA timer callback: old3s wait interrupted by PNA2s callback, callback new2s wait yielded; first text CALLBACK_TEST PC{callback_pc} at tick{}, one click returned to original CO_01 PC2278.", callback_tick.get());
}

#[test]
#[ignore = "constructed text/timer callback script using licensed original archives"]
fn pna_callback_timer_preserves_old_text_wait_until_input_before_new_text() {
    let (files, _fixture, callback_pc) = fixture_variant(false, TimerFixture::DuringText);
    let stage = Cell::new(0);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0usize);
    let waited_after_timer = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            let script = String::from_utf16(&text.script).unwrap();
            match stage.get() {
                0 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    stage.set(1);
                }
                1 => {
                    assert!(waited_after_timer.get());
                    assert_eq!(
                        inputs.get(),
                        1,
                        "old text must complete before callback submits new text"
                    );
                    assert_eq!(ticks.get(), 250);
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CALLBACK_TEST", callback_pc)
                    );
                    stage.set(2);
                }
                2 => {
                    assert_eq!(inputs.get(), 2);
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2323));
                    stage.set(3);
                    return false;
                }
                _ => panic!("unexpected text page"),
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(
                        ticks.get() <= 250,
                        "timer callback stalled after timer completion"
                    );
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = stage.get() == 2 || (stage.get() == 1 && ticks.get() == 250);
                    if stage.get() == 1 && ticks.get() == 250 {
                        assert_eq!(inputs.get(), 0);
                        waited_after_timer.set(true);
                    }
                    if *advance {
                        inputs.set(inputs.get() + 1);
                    }
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("old text is consumed before callback new text exists")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 3);
    assert_eq!(inputs.get(), 2);
    println!("Text/timer callback: held original CO_01 PC2278 for250 ticks, PNA callback entered at125 and new2s timer yielded; old text still blocked after timer, first click enabled CALLBACK_TEST PC{callback_pc}, second click returned to CO_01 PC2323.");
}

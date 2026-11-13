//! Licensed-resource integration fixtures; no commercial bytes are distributed.
use advhd_archive::WillV2Archive;
use advhd_probe::{Frame, OpeningFiles, ProbeScope, SceneUpdate};
use advhd_script::Footer8Envelope;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_file(self.0.join("AdvHD.cmv")).unwrap();
        fs::remove_file(self.0.join("Rio.arc")).unwrap();
        fs::remove_dir(&self.0).unwrap();
    }
}
fn decode(payload: &[u8]) -> Vec<u8> {
    Footer8Envelope::split_raw(payload)
        .unwrap()
        .encoded_body
        .iter()
        .map(|v| v.rotate_right(2))
        .collect()
}
fn encode(body: &[u8]) -> Vec<u8> {
    let mut out: Vec<_> = body.iter().map(|v| v.rotate_left(2)).collect();
    out.extend([0; 8]);
    out
}
fn pack(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut index = Vec::new();
    let mut payload: Vec<u8> = Vec::new();
    for (name, bytes) in entries {
        index.extend((bytes.len() as u32).to_le_bytes());
        index.extend((payload.len() as u32).to_le_bytes());
        for c in name.encode_utf16().chain([0]) {
            index.extend(c.to_le_bytes());
        }
        payload.extend(bytes);
    }
    let mut out = Vec::new();
    out.extend((entries.len() as u32).to_le_bytes());
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(index);
    out.extend(payload);
    out
}
fn fixture(replay: bool, repeats: i16) -> (OpeningFiles, Fixture, usize) {
    fixture_named(replay, repeats, "core")
}
fn fixture_named(replay: bool, repeats: i16, suffix: &str) -> (OpeningFiles, Fixture, usize) {
    let multi = suffix.starts_with("multi");
    let same_layer = suffix == "multi_same";
    let mut files = OpeningFiles::from_env();
    let mut opening = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&opening).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body = decode(entry.raw_payload());
    assert_eq!(body[0x27b], 0x52);
    // After the real ANA039A setup returns, continue at the original first text.
    body[0x27b..0x29c].fill(0);
    body[0x27b] = 0x06;
    body[0x27c..0x280].copy_from_slice(&0x4e8u32.to_le_bytes());
    let mut playback = b"\x52st02\0st02_ANIME\0".to_vec();
    playback.extend(0f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0f32.to_le_bytes());
    playback.extend([0, 0]);
    playback.extend(b"\x48st03\0PURE\0");
    playback.extend(repeats.to_le_bytes());
    playback.extend([if multi { 3 } else { 2 }, 0, 0]);
    if multi {
        playback.extend(if same_layer {
            b"\x48st03\0SECOND\0"
        } else {
            b"\x48st04\0SECOND\0"
        });
        playback.extend(repeats.to_le_bytes());
        playback.extend([2, 0, 0]);
    }
    let wait_pc = 0x4e8 + playback.len();
    playback.push(6);
    playback.extend(0x8acu32.to_le_bytes());
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    for (out, b) in opening[offset..offset + body.len()].iter_mut().zip(body) {
        *out = b.rotate_left(2);
    }
    let calls = fs::read(&files.calls).unwrap();
    let archive = WillV2Archive::parse(&calls).unwrap();
    let mut entries: Vec<_> = archive
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    let entry = entries
        .iter_mut()
        .find(|e| e.0.eq_ignore_ascii_case("ANA039A.ws2"))
        .unwrap();
    let mut body = decode(&entry.1);
    assert_eq!(&body[0xb1..], &[5, 0xff]);
    body.truncate(0xb1);
    // Select actual retained frame3, not a synthetic substitute image.
    body.extend(b"\x34st03\0ANA039A.PNA\0\x01\x01");
    body.extend(b"\x51st03\0STILL\0");
    body.extend(3i16.to_le_bytes());
    body.extend(0f32.to_le_bytes());
    body.push(0);
    body.extend(b"\x52st03\0STILL\0");
    body.extend(0f32.to_le_bytes());
    body.extend(0i16.to_le_bytes());
    body.extend(0f32.to_le_bytes());
    body.extend([0, 0]);
    let segments: &[(f32, f32)] = if multi {
        &[(64., 8.192)]
    } else if replay {
        &[(20., 2.), (30., 2.), (-10., 2.)]
    } else {
        &[(40., 8.)]
    };
    for &(x, duration) in segments {
        body.extend(b"\x47st03\0PURE\0");
        body.extend(1u16.to_le_bytes());
        body.extend([0, 0]);
        for f in [x, 0., 0., 0., duration] {
            body.extend(f.to_le_bytes());
        }
        body.extend(0i16.to_le_bytes());
        body.extend(0f32.to_le_bytes());
    }
    if multi {
        // The second original sprite is a stationary control when both named
        // tracks are registered on st03.
        body.extend(b"\x34st04\0ANA039A.PNA\0\x01\x01");
        body.extend(b"\x51st04\0STILL\0");
        body.extend(3i16.to_le_bytes());
        body.extend(0f32.to_le_bytes());
        body.push(0);
        body.extend(b"\x52st04\0STILL\0");
        body.extend(0f32.to_le_bytes());
        body.extend(0i16.to_le_bytes());
        body.extend(0f32.to_le_bytes());
        body.extend([0, 0]);
        for (layer, x) in [(b"st03".as_slice(), -300f32), (b"st04".as_slice(), 300f32)] {
            for (property, values) in [(0u16, [x, 0., 0., 0.]), (2, [0.35, 0.35, 0., 0.])] {
                body.push(0x46);
                body.extend(layer);
                body.push(0);
                body.extend(property.to_le_bytes());
                body.push(0);
                for value in values {
                    body.extend(value.to_le_bytes());
                }
            }
        }
        body.extend(if same_layer {
            b"\x47st03\0SECOND\0"
        } else {
            b"\x47st04\0SECOND\0"
        });
        body.extend(1u16.to_le_bytes());
        body.extend([0, 0]);
        for value in [if same_layer { -48f32 } else { -96f32 }, 0., 0., 0., 12.288] {
            body.extend(value.to_le_bytes());
        }
        body.extend(0i16.to_le_bytes());
        body.extend(0f32.to_le_bytes());
    }
    body.extend([5, 0xff]);
    entry.1 = encode(&body);
    let calls = pack(&entries);
    let name = if same_layer {
        if repeats == 0 {
            "round98-same-layer"
        } else {
            "round98-same-layer-replay"
        }
    } else if multi {
        if repeats == 0 {
            "round98-multi"
        } else {
            "round98-multi-replay"
        }
    } else if suffix == "marker" {
        "round97-pure-marker"
    } else if repeats == -1 {
        "round97-pure-infinite"
    } else if replay {
        "round97-pure-replay"
    } else {
        "round97-pure-single"
    };
    if let Some(dir) =
        std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR").filter(|_| !suffix.starts_with("multi-"))
    {
        let dir = PathBuf::from(dir);
        fs::write(dir.join(format!("{name}-opening.arc")), &opening).unwrap();
        fs::write(dir.join(format!("{name}-calls.arc")), &calls).unwrap();
    }
    let dir = std::env::temp_dir().join(format!(
        "advhd-pure-{}-{replay}-{repeats}-{suffix}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    files.opening = dir.join("AdvHD.cmv");
    files.calls = dir.join("Rio.arc");
    fs::write(&files.opening, opening).unwrap();
    fs::write(&files.calls, calls).unwrap();
    println!("PURE_FIXTURE name={name} script=CO_01 wait_pc={wait_pc} mode2 repeat={repeats} segments={segments:?}");
    (files, Fixture(dir), wait_pc)
}
fn run(replay: bool, early: bool) -> (Frame, u32) {
    let (files, _fixture, pc) = fixture(replay, i16::from(replay));
    let target = Cell::new(false);
    let polls = Cell::new(0u32);
    let ticks = Cell::new(0u32);
    let ends = Cell::new(0);
    let published = Cell::new(0);
    let after = RefCell::new(None);
    let initial = RefCell::new(None);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_tilted_character()
        },
        |_, wait, _, render| {
            assert_eq!(wait.next_pc, 2278);
            after.replace(Some(render()));
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait {
                    script,
                    pc: actual,
                    render,
                    ..
                } if script == "CO_01" && actual == pc => {
                    assert!(!target.replace(true));
                    published.set(published.get() + 1);
                    initial.replace(Some(render()));
                }
                SceneUpdate::PollAnimationWait { advance, .. } if target.get() => {
                    polls.set(polls.get() + 1);
                    *advance = early && polls.get() == 60;
                }
                SceneUpdate::AnimationWaitEnd { .. } if target.get() => {
                    ends.set(ends.get() + 1);
                }
                SceneUpdate::EffectTick(_) | SceneUpdate::AnimationTick(_) if target.get() => {
                    ticks.set(ticks.get() + 1);
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(published.get(), 1);
    assert_eq!(ends.get(), 1);
    let after = after.into_inner().unwrap();
    assert!(
        after.argb != initial.into_inner().unwrap().argb,
        "real frame must move"
    );
    // One selected registration becomes input_accept0. No poll can cancel a later replay.
    assert_eq!(
        polls.get(),
        if early {
            60
        } else if replay {
            750
        } else {
            500
        }
    );
    (after, ticks.get())
}
#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn pure_animation_click_finishes_next_update_and_matches_natural_pixels() {
    let (early, ticks) = run(false, true);
    let (natural, _) = run(false, false);
    assert_eq!(ticks, 60);
    assert!(early.argb == natural.argb, "single final pixels differ");
}
#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn pure_multisegment_click_finishes_current_round_then_replays_naturally() {
    let (early, ticks) = run(true, true);
    let (natural, _) = run(true, false);
    assert_eq!(ticks, 437);
    assert!(early.argb == natural.argb, "replayed final pixels differ");
}

#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn pure_infinite_replay_survives_old_frame_limit_until_host_cancellation() {
    let (files, _fixture, pc) = fixture(true, -1);
    let active = Cell::new(false);
    let polls = Cell::new(0u32);
    let ticks = Cell::new(0u32);
    let ended = Cell::new(0u32);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_tilted_character()
        },
        |_, _, _, _| panic!("infinite whole replay must not advance to text"),
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait {
                    script: "CO_01",
                    pc: actual,
                    ..
                } if actual == pc => active.set(true),
                SceneUpdate::PollAnimationWait { advance, .. } if active.get() => {
                    polls.set(polls.get() + 1);
                    *advance = polls.get() == 60;
                }
                SceneUpdate::AnimationWaitEnd { .. } if active.get() => ended.set(ended.get() + 1),
                SceneUpdate::AnimationTick(_) | SceneUpdate::EffectTick(_) if active.get() => {
                    ticks.set(ticks.get() + 1);
                    return ticks.get() < 1100;
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!((polls.get(), ticks.get(), ended.get()), (60, 1100, 1));
}

#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn natural_animation_then_text_preserves_original_autosave_marker() {
    let (files, _fixture, _) = fixture_named(false, 0, "marker");
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body = decode(entry.raw_payload());
    assert_eq!(body[2278], 0x15); // Original next page's leading operation.
    let mut branch = vec![0x19, 0x14];
    branch.extend(0u32.to_le_bytes());
    branch.extend(b"char\0After marker%K%P\0\0");
    let after = 2278 + branch.len();
    branch.push(6);
    branch.extend(2323u32.to_le_bytes());
    assert!(branch.len() <= 2323 - 2278);
    body[2278..2323].fill(0);
    body[2278..2278 + branch.len()].copy_from_slice(&branch);
    for (out, b) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = b.rotate_left(2);
    }
    fs::write(&files.opening, &bytes).unwrap();
    if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        fs::write(
            PathBuf::from(dir).join("round97-pure-marker-opening.arc"),
            &bytes,
        )
        .unwrap();
    }
    let pages = RefCell::new(Vec::new());
    let markers = RefCell::new(Vec::new());
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_tilted_character()
        },
        |_, wait, _, _| {
            pages.borrow_mut().push(wait.next_pc);
            pages.borrow().len() < 3
        },
        |_| {},
        |event| {
            if let SceneUpdate::AutoSave {
                script,
                pc,
                ordinal,
                enabled,
                ..
            } = event
            {
                assert_eq!(script, "CO_01");
                assert!(enabled);
                markers.borrow_mut().push((pc, ordinal));
            }
            true
        }
    ));
    assert_eq!(*pages.borrow(), [2278, after, 3301]);
    assert_eq!(*markers.borrow(), [(2279, 1)]);
    println!(
        "PURE_MARKER natural B1301 -> T2278 -> marker pc2279/ordinal1 -> T{after} -> resume instruction2323 -> original T3301"
    );
}

fn run_multi(repeats: i16, early: bool) -> (Frame, u32) {
    run_layers(repeats, early, false)
}
fn run_layers(repeats: i16, early: bool, same_layer: bool) -> (Frame, u32) {
    let (files, _fixture, pc) = fixture_named(
        false,
        repeats,
        if same_layer { "multi_same" } else { "multi" },
    );
    let active = Cell::new(false);
    let polls = Cell::new(0u32);
    let ticks = Cell::new(0u32);
    let published = Cell::new(0);
    let ended = Cell::new(0);
    let frame = RefCell::new(None);
    let before = RefCell::new(None);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_tilted_character()
        },
        |_, wait, _, render| {
            assert_eq!(wait.next_pc, 2278);
            frame.replace(Some(render()));
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait {
                    script, pc: actual, ..
                } if actual == pc && script == "CO_01" => {
                    active.set(true);
                    assert_eq!(script, "CO_01");
                    assert_eq!(actual, pc);
                    published.set(published.get() + 1);
                }
                SceneUpdate::PollAnimationWait { advance, .. } if active.get() => {
                    polls.set(polls.get() + 1);
                    *advance = early && polls.get() == 60;
                }
                SceneUpdate::AnimationWaitEnd { .. } if active.get() => ended.set(ended.get() + 1),
                SceneUpdate::AnimationTick(_) | SceneUpdate::EffectTick(_)
                    if published.get() > 0 =>
                {
                    ticks.set(ticks.get() + 1)
                }
                SceneUpdate::AnimationMotion { render, .. }
                | SceneUpdate::Motion { render, .. }
                    if published.get() > 0 && ticks.get() < 60 =>
                {
                    before.replace(Some(render()));
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(
        published.get(),
        if early { 1 } else { 2 },
        "natural completion moves the token to the remaining registration"
    );
    assert_eq!(ended.get(), if early { 1 } else { 2 });
    assert_eq!(
        polls.get(),
        if early {
            60
        } else {
            768 * (repeats as u32 + 1)
        }
    );
    let frame = frame.into_inner().unwrap();
    let before = before.into_inner().unwrap();
    // Each scaled original sprite occupies a separate half of the viewport.
    for half in 0..if same_layer { 1 } else { 2 } {
        assert!(
            (0..frame.height).any(|y| {
                let row = y as usize * frame.width as usize;
                let start = row + half * frame.width as usize / 2;
                let end = start + frame.width as usize / 2;
                frame.argb[start..end] != before.argb[start..end]
            }),
            "layer in half {half} must visibly reach its own endpoint"
        );
    }
    if same_layer {
        for y in 0..frame.height {
            let start = y as usize * frame.width as usize + frame.width as usize / 2;
            let end = (y as usize + 1) * frame.width as usize;
            assert!(
                frame.argb[start..end] == before.argb[start..end],
                "unselected control sprite must remain unchanged"
            );
        }
    }
    let java_hash = frame
        .argb
        .iter()
        .fold(1i32, |h, p| h.wrapping_mul(31).wrapping_add(*p));
    println!(
        "MULTI_FINAL_HASH same_layer={same_layer} repeats={repeats} early={early} hash={java_hash}"
    );
    println!(
        "MULTI repeats={repeats} early={early} B={pc} T=2278 ticks={} polls={}",
        ticks.get(),
        polls.get()
    );
    (frame, ticks.get())
}

#[test]
#[ignore = "requires licensed original archives"]
fn two_layers_one_input_finishes_both_and_preserves_each_replay() {
    for repeats in [0, 1] {
        let (natural, natural_ticks) = run_multi(repeats, false);
        let (early, early_ticks) = run_multi(repeats, true);
        if natural.argb != early.argb {
            let changed: Vec<_> = natural
                .argb
                .iter()
                .zip(&early.argb)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .take(12)
                .collect();
            println!("MULTI_PIXEL_DIFF repeats={repeats} first={changed:?}");
        }
        assert!(
            natural.argb == early.argb,
            "all layer endpoints match natural playback"
        );
        assert_eq!(natural_ticks, 768 * (repeats as u32 + 1));
        assert_eq!(early_ticks, 60 + 768 * repeats as u32);
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn two_names_on_one_layer_preserve_both_controllers_and_replays() {
    for repeats in [0, 1] {
        let (natural, natural_ticks) = run_layers(repeats, false, true);
        let (early, early_ticks) = run_layers(repeats, true, true);
        assert!(
            natural.argb == early.argb,
            "both same-layer tracks reach the natural endpoint"
        );
        assert_eq!(natural_ticks, 768 * (repeats as u32 + 1));
        assert_eq!(early_ticks, 60 + 768 * repeats as u32);
    }
}

fn mixed_fixture(
    timer_mode: u8,
    repeats: i16,
    animation_mode: u8,
) -> (OpeningFiles, Fixture, usize) {
    mixed_fixture_named(timer_mode, repeats, animation_mode, "legacy")
}
fn mixed_fixture_named(
    timer_mode: u8,
    repeats: i16,
    animation_mode: u8,
    suffix: &str,
) -> (OpeningFiles, Fixture, usize) {
    let (files, fixture, _) = fixture_named(
        false,
        0,
        &format!("multi-mixed-{timer_mode}-{repeats}-{animation_mode}-{suffix}"),
    );
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body = decode(entry.raw_payload());
    let voice =
        advhd_script::Decoder::new(&body[23061..], advhd_script::Profile::AdvHd19910Candidate)
            .next_instruction()
            .unwrap()
            .unwrap();
    assert_eq!(voice.opcode, 0x28);
    let original_voice = body[23061..23061 + voice.next_pc].to_vec();
    let mut playback = b"\x52st02\0st02_ANIME\0".to_vec();
    playback.extend(2f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0f32.to_le_bytes());
    playback.push(2);
    playback.extend(b"CALLBACK_MIX\0");
    playback.extend(b"\x48st03\0PURE\0");
    playback.extend(0i16.to_le_bytes());
    playback.extend([animation_mode, 0, 0]);
    playback.extend(b"\x11gate\0\0");
    playback.extend(10f32.to_le_bytes());
    playback.extend(b"\x12gate\0");
    playback.extend([timer_mode, 0]);
    playback.push(6);
    playback.extend(0x8acu32.to_le_bytes());
    assert!(playback.len() <= 0x548 - 0x4e8);
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    for (out, b) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = b.rotate_left(2);
    }
    fs::write(&files.opening, &bytes).unwrap();
    let calls = fs::read(&files.calls).unwrap();
    let archive = WillV2Archive::parse(&calls).unwrap();
    let mut entries: Vec<_> = archive
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    let setup = entries
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("ANA039A.ws2"))
        .unwrap();
    let mut setup_body = decode(&setup.1);
    assert_eq!(&setup_body[setup_body.len() - 2..], &[5, 255]);
    setup_body.truncate(setup_body.len() - 2);
    setup_body.extend(original_voice);
    setup_body.extend([5, 255]);
    setup.1 = encode(&setup_body);
    let mut callback = b"\x48st04\0SECOND\0".to_vec();
    callback.extend(repeats.to_le_bytes());
    callback.extend([3, 0, 0]);
    callback.push(0x14);
    callback.extend(0u32.to_le_bytes());
    callback.extend(b"charHIN\0Mixed callback%K%P\0\0");
    let text_pc = callback.len();
    callback.extend([5, 0xff]);
    entries.push(("CALLBACK_MIX.ws2".into(), encode(&callback)));
    let calls = pack(&entries);
    fs::write(&files.calls, &calls).unwrap();
    if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        let name = if animation_mode == 0 {
            "round98-timer-only".to_owned()
        } else {
            format!("round98-mixed-{timer_mode}-{repeats}")
        };
        fs::write(dir.join(format!("{name}-opening.arc")), bytes).unwrap();
        fs::write(dir.join(format!("{name}-calls.arc")), calls).unwrap();
    }
    (files, fixture, text_pc)
}

#[test]
#[ignore = "requires licensed original archives"]
fn mixed_timer_consumes_only_its_gesture_and_preserves_callback_text() {
    for (timer_mode, repeats) in [(0, 0), (1, 0), (1, 1)] {
        let (files, _fixture, text_pc) = mixed_fixture(timer_mode, repeats, 3);
        let stage = Cell::new(0);
        let ticks = Cell::new(0u32);
        let inputs = Cell::new(0);
        let retained = Cell::new(0);
        let effects = Cell::new(0);
        let consumed = Cell::new(0);
        let active = Cell::new(false);
        let voice_played = Cell::new(false);
        let voice_stops = Cell::new(0);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                retain_history_checkpoints: false,
                delegate_audio_playback: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                let script = String::from_utf16(&text.script).unwrap();
                if stage.get() == 0 {
                    assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_MIX", text_pc));
                    stage.set(1);
                    can_continue
                } else {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    println!("MIXED mode={timer_mode} repeats={repeats} callback_pc={text_pc} ticks={} inputs={} retained={} effects={} consumed={}",ticks.get(),inputs.get(),retained.get(),effects.get(),consumed.get());
                    stage.set(2);
                    false
                }
            },
            |event| {
                match event {
                    advhd_probe::AudioEvent::Play(track) if track.slot == "charHIN" => {
                        assert_eq!(track.offset, 202373217);
                        voice_played.set(true);
                    }
                    advhd_probe::AudioEvent::Stop { slot, .. }
                        if slot == "charHIN" && voice_played.get() =>
                    {
                        assert_eq!(
                            inputs.get(),
                            if timer_mode == 1 { 2 } else { 1 },
                            "timer-retained page must not stop the actual voice slot"
                        );
                        voice_stops.set(voice_stops.get() + 1);
                    }
                    _ => {}
                }
            },
            |event| {
                match event {
                    SceneUpdate::AnimationWait { script, pc, .. }
                        if script == "CO_01" && pc > 1256 =>
                    {
                        active.set(true)
                    }
                    SceneUpdate::Tick(_)
                    | SceneUpdate::EffectTick(_)
                    | SceneUpdate::AnimationTick(_)
                        if active.get() =>
                    {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1500);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = stage.get() == 1
                            && ((inputs.get() == 0 && ticks.get() == 150)
                                || (timer_mode == 1 && inputs.get() == 1 && ticks.get() == 160));
                        if *advance {
                            inputs.set(inputs.get() + 1);
                        }
                    }
                    SceneUpdate::TextWaitRemaining { clear_page, .. } => {
                        assert!(!clear_page);
                        retained.set(retained.get() + 1);
                    }
                    SceneUpdate::AnimationInputAccepted => effects.set(effects.get() + 1),
                    SceneUpdate::TextPageConsumed if stage.get() == 1 => {
                        consumed.set(consumed.get() + 1)
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(stage.get(), 2);
        assert!(voice_played.get());
        assert_eq!(voice_stops.get(), 1);
        assert_eq!(inputs.get(), if timer_mode == 1 { 2 } else { 1 });
        assert_eq!(retained.get(), u32::from(timer_mode == 1));
        assert_eq!(effects.get(), if timer_mode == 1 { 2 } else { 1 });
        assert_eq!(consumed.get(), 1);
        assert_eq!(
            ticks.get(),
            if timer_mode == 1 {
                161 + 768 * repeats as u32
            } else {
                625
            }
        );
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn selected_timer_resumes_dispatch_without_an_artificial_frame() {
    let (files, _fixture, _) = mixed_fixture(1, 0, 0);
    let active = Cell::new(false);
    let ticks = Cell::new(0u32);
    let polls = Cell::new(0u32);
    let end = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, _, _| {
            assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
            assert_eq!(wait.next_pc, 2278);
            assert_eq!((polls.get(), ticks.get(), end.get()), (60, 59, 1));
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait { script, pc, id, .. }
                    if script == "CO_01" && pc > 1256 =>
                {
                    assert_eq!(pc, 1332);
                    println!("TIMER_ONLY B={pc} token={id} after=2278");
                    assert!(
                        id >= 1 << 62,
                        "the nonblocking animation has no input token"
                    );
                    active.set(true);
                }
                SceneUpdate::PollAnimationWait { advance, .. } if active.get() => {
                    polls.set(polls.get() + 1);
                    *advance = polls.get() == 60;
                }
                SceneUpdate::AnimationWaitEnd { .. } if active.get() => end.set(end.get() + 1),
                SceneUpdate::Tick(_)
                | SceneUpdate::EffectTick(_)
                | SceneUpdate::AnimationTick(_)
                    if active.get() =>
                {
                    ticks.set(ticks.get() + 1);
                }
                _ => {}
            }
            true
        }
    ));
}

#[test]
#[ignore = "requires licensed original archives"]
fn ordinary_pc_replay_waits_before_consuming_text_with_active_animations() {
    let (files, _fixture, _) = fixture_named(false, 0, "multi-natural-text");
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body = decode(entry.raw_payload());
    let mut playback = b"\x52st02\0st02_ANIME\0".to_vec();
    playback.extend(0f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0f32.to_le_bytes());
    playback.extend([0, 0]);
    for (layer, name) in [
        (b"st03".as_slice(), b"PURE".as_slice()),
        (b"st04".as_slice(), b"SECOND".as_slice()),
    ] {
        playback.push(0x48);
        playback.extend(layer);
        playback.push(0);
        playback.extend(name);
        playback.push(0);
        playback.extend(0i16.to_le_bytes());
        playback.extend([3, 0, 0]);
    }
    playback.push(0x14);
    playback.extend(0u32.to_le_bytes());
    playback.extend(b"char\0Wait%K%P\0\0");
    let inline_pc = 0x4e8 + playback.len();
    playback.push(6);
    playback.extend(0x8acu32.to_le_bytes());
    assert!(playback.len() <= 0x548 - 0x4e8);
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    for (out, b) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = b.rotate_left(2);
    }
    fs::write(&files.opening, &bytes).unwrap();
    if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        fs::write(dir.join("round98-natural-text-opening.arc"), bytes).unwrap();
        fs::copy(&files.calls, dir.join("round98-natural-text-calls.arc")).unwrap();
    }
    let stage = Cell::new(0);
    let ticks = Cell::new(0u32);
    let declined = Cell::new(0);
    let consumed = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, can_continue, render| {
            if stage.get() == 0 {
                assert_eq!(wait.next_pc, inline_pc);
                stage.set(1);
                can_continue
            } else {
                assert_eq!(wait.next_pc, 2278);
                assert_eq!(ticks.get(), 768);
                let hash = render()
                    .argb
                    .iter()
                    .fold(1i32, |h, p| h.wrapping_mul(31).wrapping_add(*p));
                assert_eq!(hash, 1115733386);
                println!("NATURAL_TEXT inline_pc={inline_pc} after_pc=2278 ticks={} declined={} final_hash={hash}",ticks.get(),declined.get());
                stage.set(2);
                false
            }
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::PollParallelText {
                    can_auto_advance,
                    advance,
                    ..
                } if stage.get() == 1 => {
                    *advance = can_auto_advance;
                    if !can_auto_advance {
                        declined.set(declined.get() + 1);
                    }
                }
                SceneUpdate::Tick(_)
                | SceneUpdate::EffectTick(_)
                | SceneUpdate::AnimationTick(_)
                    if stage.get() == 1 =>
                {
                    ticks.set(ticks.get() + 1)
                }
                SceneUpdate::AnimationInputAccepted if stage.get() == 1 => {
                    panic!("PC replay must not invent an animation interruption")
                }
                SceneUpdate::TextPageConsumed if stage.get() == 1 => {
                    consumed.set(consumed.get() + 1)
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 2);
    assert_eq!(declined.get(), 768);
    assert_eq!(consumed.get(), 1);
}

fn pna_input_fixture(repeats: i16) -> (OpeningFiles, Fixture, usize) {
    pna_input_fixture_named(repeats, "pna-input")
}
fn pna_input_fixture_named(repeats: i16, suffix: &str) -> (OpeningFiles, Fixture, usize) {
    let (files, fixture, text_pc) = mixed_fixture_named(1, repeats, 3, suffix);
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let mut body = decode(entry.raw_payload());
    let mut playback = b"\x52st02\0st02_ANIME\0".to_vec();
    playback.extend(2f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0f32.to_le_bytes());
    playback.push(2);
    playback.extend(b"CALLBACK_MIX\0");
    playback.extend(b"\x48st03\0PURE\0");
    playback.extend(0i16.to_le_bytes());
    playback.extend([3, 0, 0]);
    playback.extend(b"\x52st03\0INPUT\0");
    playback.extend(10f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0f32.to_le_bytes());
    playback.extend([2, 0]);
    playback.push(6);
    playback.extend(0x8acu32.to_le_bytes());
    assert!(playback.len() <= 0x548 - 0x4e8);
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    for (out, b) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = b.rotate_left(2);
    }
    fs::write(&files.opening, &bytes).unwrap();
    let calls = fs::read(&files.calls).unwrap();
    let archive = WillV2Archive::parse(&calls).unwrap();
    let mut entries: Vec<_> = archive
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    let setup = entries
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("ANA039A.ws2"))
        .unwrap();
    let mut setup_body = decode(&setup.1);
    assert_eq!(&setup_body[setup_body.len() - 2..], &[5, 255]);
    setup_body.truncate(setup_body.len() - 2);
    // This fixture starts INPUT directly. Do not leave the helper's distinct
    // STILL track active on this same layer: that combination is unsupported.
    let mut decoder =
        advhd_script::Decoder::new(&setup_body, advhd_script::Profile::AdvHd19910Candidate);
    let mut filtered = Vec::new();
    let mut previous_pc = 0;
    while let Some(instruction) = decoder.next_instruction().unwrap() {
        let omit = match instruction.opcode {
            0x51 => {
                let p = advhd_script::native_pna::PnaKeyParameters::parse(instruction.operands)
                    .unwrap();
                p.layer == b"st03" && p.animation == b"STILL"
            }
            0x52 => {
                let p = advhd_script::native_pna::PnaPlayParameters::parse(instruction.operands)
                    .unwrap();
                p.layer == b"st03" && p.animation == b"STILL"
            }
            _ => false,
        };
        if !omit {
            filtered.extend_from_slice(&setup_body[previous_pc..instruction.next_pc]);
        }
        previous_pc = instruction.next_pc;
    }
    setup_body = filtered;

    // Original ANA039A keys, verified by the existing real PNA callback fixture.
    for (frame, fraction) in [(0i16, 0f32), (1, 0.25), (2, 0.5), (3, 0.75)] {
        setup_body.extend(b"\x51st03\0INPUT\0");
        setup_body.extend(frame.to_le_bytes());
        setup_body.extend(fraction.to_le_bytes());
        setup_body.push(0);
    }
    setup_body.extend([5, 255]);
    setup.1 = encode(&setup_body);
    let calls = pack(&entries);
    fs::write(&files.calls, &calls).unwrap();
    if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        fs::write(
            dir.join(format!("round99-pna-input-{repeats}-opening.arc")),
            bytes,
        )
        .unwrap();
        fs::write(
            dir.join(format!("round99-pna-input-{repeats}-calls.arc")),
            calls,
        )
        .unwrap();
    }
    (files, fixture, text_pc)
}

#[test]
#[ignore = "requires licensed original archives"]
fn pna_input_consumes_one_gesture_without_stopping_playback_or_callback_text() {
    for repeats in [0, 1] {
        let (files, _fixture, text_pc) = pna_input_fixture(repeats);
        let stage = Cell::new(0);
        let ticks = Cell::new(0u32);
        let inputs = Cell::new(0);
        let retained = Cell::new(0);
        let effects = Cell::new(0);
        let consumed = Cell::new(0);
        let active = Cell::new(false);
        let pna_frames = RefCell::new(Vec::new());
        let voice_played = Cell::new(false);
        let voice_stops = Cell::new(0);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                retain_history_checkpoints: false,
                delegate_audio_playback: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, render| {
                let script = String::from_utf16(&text.script).unwrap();
                if stage.get() == 0 {
                    assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_MIX", text_pc));
                    stage.set(1);
                    can_continue
                } else {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    println!("PNA_INPUT repeats={repeats} callback_pc={text_pc} ticks={} inputs={} retained={} effects={} consumed={}", ticks.get(), inputs.get(), retained.get(), effects.get(), consumed.get());
                    let frame = render();
                    let hash = frame
                        .argb
                        .iter()
                        .fold(1i32, |h, p| h.wrapping_mul(31).wrapping_add(*p));
                    println!("PNA_INPUT_FINAL repeats={repeats} hash={hash}");
                    stage.set(2);
                    false
                }
            },
            |event| match event {
                advhd_probe::AudioEvent::Play(track) if track.slot == "charHIN" => {
                    assert_eq!(track.offset, 202373217);
                    voice_played.set(true);
                }
                advhd_probe::AudioEvent::Stop { slot, .. }
                    if slot == "charHIN" && voice_played.get() =>
                {
                    assert_eq!(inputs.get(), 2);
                    voice_stops.set(voice_stops.get() + 1);
                }
                _ => {}
            },
            |event| {
                match event {
                    SceneUpdate::AnimationWait { script, pc, .. }
                        if script == "CO_01" && pc > 1256 =>
                    {
                        active.set(true)
                    }
                    SceneUpdate::Tick(_)
                    | SceneUpdate::EffectTick(_)
                    | SceneUpdate::AnimationTick(_)
                        if active.get() =>
                    {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1500);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = stage.get() == 1
                            && ((inputs.get() == 0 && ticks.get() == 150)
                                || (inputs.get() == 1 && ticks.get() == 500));
                        if *advance {
                            inputs.set(inputs.get() + 1);
                        }
                    }
                    SceneUpdate::IdleMotion { render, .. }
                    | SceneUpdate::Motion { render, .. }
                    | SceneUpdate::AnimationMotion { render, .. }
                        if inputs.get() == 1
                            && (((200..210).contains(&ticks.get())
                                && pna_frames.borrow().is_empty())
                                || ((400..410).contains(&ticks.get())
                                    && pna_frames.borrow().len() == 1)) =>
                    {
                        let frame = render();
                        let half: Vec<_> = frame
                            .argb
                            .chunks(frame.width as usize)
                            .flat_map(|row| row[..frame.width as usize / 2].iter().copied())
                            .collect();
                        pna_frames.borrow_mut().push(half);
                    }
                    SceneUpdate::TextWaitRemaining { clear_page, .. } => {
                        assert!(!clear_page);
                        retained.set(retained.get() + 1);
                    }
                    SceneUpdate::AnimationInputAccepted => effects.set(effects.get() + 1),
                    SceneUpdate::TextPageConsumed if stage.get() == 1 => {
                        consumed.set(consumed.get() + 1)
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(
            (
                stage.get(),
                inputs.get(),
                retained.get(),
                effects.get(),
                consumed.get(),
                voice_stops.get()
            ),
            (2, 2, 1, 2, 1, 1)
        );
        assert_eq!(ticks.get(), 501 + 768 * repeats as u32);
        let frames = pna_frames.into_inner();
        assert_eq!(frames.len(), 2);
        assert_ne!(frames[0], frames[1], "selected PNA wait must leave its playback running after the positional animation stopped");
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn pure_pna_input_without_callbacks_advances_all_clocks_and_resumes_immediately() {
    for early in [false, true] {
        let (files, fixture, _) = pna_input_fixture_named(0, "pure-pna-input");
        let mut bytes = fs::read(&files.opening).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        let entry = archive
            .entries()
            .iter()
            .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
            .unwrap();
        let offset = entry.payload_offset();
        let mut body = decode(entry.raw_payload());
        // Remove the separate nonempty callback and start only A followed by PNA.
        let mut sequence = b"\x48st03\0PURE\0".to_vec();
        sequence.extend(0i16.to_le_bytes());
        sequence.extend([3, 0, 0]);
        sequence.extend(b"\x52st03\0INPUT\0");
        sequence.extend(10f32.to_le_bytes());
        sequence.extend(0i16.to_le_bytes());
        sequence.extend(0f32.to_le_bytes());
        sequence.extend([2, 0]);
        sequence.push(6);
        sequence.extend(0x8acu32.to_le_bytes());
        body[0x4e8..0x548].fill(0);
        body[0x4e8..0x4e8 + sequence.len()].copy_from_slice(&sequence);
        for (out, b) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
            *out = b.rotate_left(2);
        }
        fs::write(&files.opening, &bytes).unwrap();
        if early {
            if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
                let dir = PathBuf::from(dir);
                fs::write(dir.join("round99-pure-pna-opening.arc"), &bytes).unwrap();
                fs::copy(&files.calls, dir.join("round99-pure-pna-calls.arc")).unwrap();
            }
        }
        let active = Cell::new(false);
        let ticks = Cell::new(0u32);
        let inputs = Cell::new(0);
        let polls = Cell::new(0u32);
        let seen = Cell::new(false);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                retain_history_checkpoints: false,
                delegate_audio_playback: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, _, _| {
                assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
                assert_eq!(wait.next_pc, 2278);
                seen.set(true);
                false
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::AnimationWait { script, pc, .. }
                        if script == "CO_01" && pc > 1256 =>
                    {
                        println!("PURE_PNA_B pc={pc}");
                        active.set(true)
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } if active.get() => {
                        polls.set(polls.get() + 1);
                        *advance = early && polls.get() == 60;
                        if *advance {
                            inputs.set(inputs.get() + 1);
                        }
                    }
                    SceneUpdate::Tick(_)
                    | SceneUpdate::EffectTick(_)
                    | SceneUpdate::AnimationTick(_)
                        if active.get() =>
                    {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1000);
                    }
                    _ => {}
                }
                true
            }
        ));
        assert!(seen.get());
        assert_eq!(inputs.get(), u32::from(early));
        assert_eq!(ticks.get(), if early { 60 } else { 625 });
        println!(
            "PURE_PNA early={early} ticks={} polls={}",
            ticks.get(),
            polls.get()
        );
        drop(fixture);
    }
}

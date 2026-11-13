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
    playback.extend([2, 0, 0]);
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
    let segments: &[(f32, f32)] = if replay {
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
    body.extend([5, 0xff]);
    entry.1 = encode(&body);
    let calls = pack(&entries);
    let name = if suffix == "marker" {
        "round97-pure-marker"
    } else if repeats == -1 {
        "round97-pure-infinite"
    } else if replay {
        "round97-pure-replay"
    } else {
        "round97-pure-single"
    };
    if let Some(dir) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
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
    println!("PURE_FIXTURE name={name} script=CO_01 wait_pc={wait_pc} mode2 repeat={} segments={segments:?}",i16::from(replay));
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

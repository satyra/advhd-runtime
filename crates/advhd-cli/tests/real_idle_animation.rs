use advhd_probe::{OpeningFiles, ProbeScope, SceneUpdate};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
};

#[test]
#[ignore = "requires licensed original game archives"]
fn original_looping_layer_keeps_moving_during_text_input_wait() {
    const TARGET: usize = 0x1b995;
    let held = Cell::new(false);
    let polls = Cell::new(0u32);
    let continued = Cell::new(None);
    let frames = RefCell::new(BTreeSet::new());
    let cancelled = advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &OpeningFiles::from_env(),
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_layer_mask_sequence()
        },
        |_, wait, can_continue, _| {
            if held.get() {
                continued.set(Some(wait.next_pc));
                return false;
            }
            if wait.next_pc == TARGET {
                held.set(true);
                assert!(can_continue);
            }
            can_continue
        },
        |_| {},
        |update| {
            match update {
                SceneUpdate::PollParallelText { advance, .. } if held.get() => {
                    polls.set(polls.get() + 1);
                    *advance = polls.get() >= 50000;
                }
                SceneUpdate::IdleMotion { pc, render, .. } if held.get() => {
                    assert_eq!(pc, 0x1b96b, "A held text page changed its script position");
                    if polls.get() > 256 && polls.get() < 49996 {
                        return true;
                    }
                    let frame = render();
                    let hash = frame.argb.iter().fold(0xcbf29ce484222325u64, |h, p| {
                        (h ^ u64::from(*p as u32)).wrapping_mul(0x100000001b3)
                    });
                    frames.borrow_mut().insert(hash);
                }
                _ => {}
            }
            true
        },
    );
    assert!(
        !cancelled,
        "Test deliberately stops after the first continued page"
    );
    assert_eq!(polls.get(), 50000);
    assert!(continued.get().is_some_and(|pc| pc > TARGET));
    println!(
        "IDLE distinct={} polls={} continued={:?}",
        frames.borrow().len(),
        polls.get(),
        continued.get()
    );
    assert!(
        frames.borrow().len() > 1,
        "The held original layer did not animate"
    );
    println!("Held CO_01 PC{TARGET} for {} native 16ms ticks, distinct frames={}, clicked once and continued to {:?}", polls.get()-1, frames.borrow().len(), continued.get());
}

#[test]
#[ignore = "constructed script using licensed original PNA frames; not a natural story path"]
fn constructed_mode0_pna_animates_and_finishes_during_an_ordinary_text_wait() {
    run_pna_idle_fixture(false);
}

#[test]
#[ignore = "constructed transformed script using licensed cropped PNA frames"]
fn constructed_cropped_pna_keeps_parent_rotation_and_scale_during_text_wait() {
    run_pna_idle_fixture(true);
}

fn run_pna_idle_fixture(transformed: bool) {
    use advhd_archive::WillV2Archive;
    use advhd_script::{Decoder, Footer8Envelope, Profile};
    use std::{fs, path::PathBuf};
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_file(self.0.join("AdvHD.cmv")).unwrap();
            if self.0.join("Rio.arc").exists() {
                fs::remove_file(self.0.join("Rio.arc")).unwrap();
            }
            fs::remove_dir(&self.0).unwrap();
        }
    }
    let mut files = OpeningFiles::from_env();
    let mut bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let offset = entry.payload_offset();
    let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
    let mut body: Vec<_> = envelope
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let mut scan = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let mut records = Vec::new();
    while let Some(i) = scan.next_instruction().unwrap() {
        records.push((i.pc, i.next_pc, i.opcode));
    }
    assert!(records.contains(&(0x27b, 0x29c, 0x52)));
    assert!(records.contains(&(0x29c, 0x29e, 0x64)) && records.contains(&(0x29e, 0x2a1, 0x37)));
    assert!(records.contains(&(0x8ac, 0x8e6, 0x14)));
    // Change only mode/duration, then bypass the following capture+clear (5 bytes)
    // to the original first text, keeping the original script PC and resources.
    let layer_end = body[0x27c..].iter().position(|&b| b == 0).unwrap() + 0x27c;
    let name_end = body[layer_end + 1..].iter().position(|&b| b == 0).unwrap() + layer_end + 1;
    let tail = name_end + 1;
    body[tail..tail + 4].copy_from_slice(&2.0f32.to_le_bytes());
    body[tail + 10] = 0;
    body[0x29c] = 0x06;
    body[0x29d..0x2a1].copy_from_slice(&0x8acu32.to_le_bytes());
    if transformed {
        // Select the original three-frame cropped resource. The four-key registration
        // fixture below repeats its final frame instead of requesting nonexistent frame 3.
        let names: Vec<_> = body[0x21d..0x247]
            .windows(7)
            .enumerate()
            .filter_map(|(i, value)| (value == b"ANA039A").then_some(0x21d + i))
            .collect();
        assert_eq!(names.len(), 2);
        for start in names.into_iter().take(1) {
            body[start..start + 7].copy_from_slice(b"ANA010A");
        }
        let mut setters = Vec::new();
        for (property, values) in [(1u8, [0.0f32, 0.0, 30.0, 0.0]), (2, [1.2, 0.8, 1.0, 0.0])] {
            setters.extend_from_slice(b"\x46st02\0");
            setters.extend_from_slice(&[property, 0, 0]);
            for value in values {
                setters.extend_from_slice(&value.to_le_bytes());
            }
        }
        setters.push(0x06);
        setters.extend_from_slice(&0x8acu32.to_le_bytes());
        body[0x29d..0x2a1].copy_from_slice(&0x4e8u32.to_le_bytes());
        body[0x4e8..0x548].fill(0x00);
        body[0x4e8..0x4e8 + setters.len()].copy_from_slice(&setters);
    }
    for (out, value) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = value.rotate_left(2);
    }
    let dir = std::env::temp_dir().join(format!(
        "advhd-pna-text-idle-{}-{transformed}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("AdvHD.cmv"), bytes).unwrap();
    if transformed {
        let mut calls = fs::read(&files.calls).unwrap();
        let archive = WillV2Archive::parse(&calls).unwrap();
        let entry = archive
            .entries()
            .iter()
            .find(|e| e.name().eq_ignore_ascii_case("ANA039A.ws2"))
            .unwrap();
        let offset = entry.payload_offset();
        let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
        let mut body: Vec<_> = envelope
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
        let mut patches = Vec::new();
        while let Some(i) = decoder.next_instruction().unwrap() {
            if i.opcode == 0x51 && body[i.next_pc - 7..i.next_pc - 5] == 3i16.to_le_bytes() {
                patches.push(i.next_pc - 7);
            }
        }
        assert_eq!(patches.len(), 1);
        body[patches[0]..patches[0] + 2].copy_from_slice(&2i16.to_le_bytes());
        for (out, value) in calls[offset..offset + body.len()].iter_mut().zip(body) {
            *out = value.rotate_left(2);
        }
        fs::write(dir.join("Rio.arc"), calls).unwrap();
        files.calls = dir.join("Rio.arc");
    }
    let fixture = Fixture(dir);
    files.opening = fixture.0.join("AdvHD.cmv");
    let held = Cell::new(false);
    let ticks = Cell::new(0u32);
    let finals = Cell::new(0);
    let final_hash = Cell::new(None);
    let next = Cell::new(None);
    let frames = RefCell::new(BTreeSet::new());
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, can_continue, _| {
            if held.get() {
                next.set(Some(wait.next_pc));
                return false;
            }
            assert_eq!(wait.next_pc, 0x8e6);
            held.set(true);
            can_continue
        },
        |_| {},
        |update| {
            match update {
                SceneUpdate::PollParallelText { advance, .. } if held.get() => {
                    ticks.set(ticks.get() + 1);
                    *advance = ticks.get() >= 129;
                }
                SceneUpdate::IdleMotion {
                    pc,
                    final_frame,
                    render,
                    ..
                } if held.get() => {
                    assert_eq!(pc, 0x8ac);
                    if final_frame {
                        finals.set(finals.get() + 1);
                    }
                    let frame = render().argb;
                    if final_frame {
                        final_hash.set(Some(
                            frame
                                .iter()
                                .fold(1i32, |h, p| h.wrapping_mul(31).wrapping_add(*p)),
                        ));
                    }
                    frames.borrow_mut().insert(frame);
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(ticks.get(), 129);
    assert_eq!(next.get(), Some(0x913));
    assert!(frames.borrow().len() >= 3);
    assert_eq!(finals.get(), 1);
    assert_eq!(
        final_hash.get(),
        Some(if transformed { 639440356 } else { 697668925 })
    );
    println!("Constructed original PNA mode0 transformed={transformed} crossed to unchanged text PC2278, advanced {} distinct native frames, emitted exactly one forced final frame, kept input pending for 128 ticks and clicked once to PC2323. final_hash={}",frames.borrow().len(),final_hash.get().unwrap());
}

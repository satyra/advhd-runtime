use std::cell::{Cell, RefCell};

use advhd_probe::{AudioEvent, OpeningFiles, ProbeScope};

#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn real_associated_voice_pan_matches_original_character_positions() {
    let pending = RefCell::new(Vec::new());
    let mut pages = Vec::new();
    let mut noncentral_voices = 0;
    let mut observed = Vec::new();
    let mut dynamic_updates = 0;
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &OpeningFiles::from_env(),
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_tilted_character()
        },
        |_, wait, can_continue, _| {
            for event in pending.borrow_mut().drain(..) {
                match event {
                    AudioEvent::Play(track) if track.associated_pan => {
                        if track.pan != 0 {
                            noncentral_voices += 1;
                            observed.push((wait.next_pc, track.slot.clone(), track.pan));
                            assert_eq!(track.source_channels, 1);
                            println!(
                                "before_text={} slot={} offset={} length={} channels={} pan={}",
                                wait.next_pc,
                                track.slot,
                                track.offset,
                                track.length,
                                track.source_channels,
                                track.pan,
                            );
                        }
                    }
                    AudioEvent::Pan {
                        slot,
                        value,
                        associated: true,
                    } => {
                        dynamic_updates += 1;
                        println!(
                            "before_text={} slot={slot} dynamic_pan={value}",
                            wait.next_pc
                        );
                    }
                    _ => {}
                }
            }
            pages.push(wait.next_pc);
            can_continue
        },
        |event| pending.borrow_mut().push(event),
        |_| true,
    ));
    assert_eq!(pages.len(), 81);
    assert_eq!(pages.last(), Some(&23146));
    assert_eq!(
        observed,
        [(22629, "charNIN".into(), -3), (23146, "charHIN".into(), 66)]
    );
    // CO_01: st01 motion at 22501 precedes NIN's 0x28 at 22530.
    // Motion at 23040 affects st02, not the still-associated NIN/st01.
    // Its mode-0 ST_QUAKE continues behind HIN's 0x28 at 23061, but this
    // bounded scope stops at the initial T23146 before any idle frame.
    // The following regression covers that already-bound voice during motion.
    assert_eq!(dynamic_updates, 0);
    println!(
        "pages={} noncentral_voices={noncentral_voices} dynamic_updates={dynamic_updates}",
        pages.len()
    );
}

#[test]
#[ignore = "requires the licensed original game directory in ADVHD_SAMPLE_DIR"]
fn real_associated_voice_pan_tracks_original_nonblocking_quake_during_text_idle() {
    let at_target = Cell::new(false);
    let polls = Cell::new(0_u32);
    let initial = RefCell::new(Vec::new());
    let updates = RefCell::new(Vec::new());
    let idle_frames = RefCell::new(Vec::new());
    let completed = advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &OpeningFiles::from_env(),
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            // The device runs beyond this page. A scope ending at T23146
            // suppresses its idle frames and observes only the initial A66.
            ..ProbeScope::through_white_flash()
        },
        |_, wait, can_continue, _| {
            if wait.next_pc == 23146 {
                assert!(can_continue);
                assert_eq!(wait.id, 80);
                at_target.set(true);
            }
            can_continue
        },
        |event| match event {
            AudioEvent::Play(track) if track.slot == "charHIN" && track.offset == 202373217 => {
                assert_eq!(track.length, 7524);
                assert_eq!(track.source_channels, 1);
                assert!(track.associated_pan);
                initial.borrow_mut().push(track.pan);
                println!("IDLE_PAN initial_A={} text=23146", track.pan);
            }
            AudioEvent::Pan {
                slot,
                value,
                associated,
            } if at_target.get() && slot == "charHIN" => {
                assert!(associated);
                updates.borrow_mut().push((polls.get() * 16, value));
                println!("IDLE_PAN logical_ms={} P={value}", polls.get() * 16);
            }
            _ => {}
        },
        |update| {
            match update {
                advhd_probe::SceneUpdate::PollParallelText { advance, .. } if at_target.get() => {
                    polls.set(polls.get() + 1);
                    *advance = false;
                    // Hold the actual displayed page through all six original
                    // segments, then stop without injecting a click or completion.
                    if polls.get() > 16 {
                        return false;
                    }
                }
                advhd_probe::SceneUpdate::IdleMotion {
                    pc,
                    final_frame,
                    logical_elapsed_ms,
                    ..
                } if at_target.get() => {
                    assert_eq!(pc, 23118);
                    idle_frames
                        .borrow_mut()
                        .push((logical_elapsed_ms, final_frame));
                }
                _ => {}
            }
            true
        },
    );
    assert!(
        !completed,
        "host intentionally stops after the final idle frame"
    );
    assert_eq!(*initial.borrow(), [66]);
    // Original native490750/425080/424050 six-segment positions, combined
    // with the verified499210 PAN2 conversion (reference-65,width1408):
    // X55->55.9283->57->56.3815->54.6791->52.314->52->53.3925->55.
    assert_eq!(
        *updates.borrow(),
        [
            (32, 67),
            (64, 66),
            (80, 65),
            (112, 66),
            (160, 67),
            (192, 66),
            (208, 65),
            (240, 66)
        ]
    );
    assert_eq!(idle_frames.borrow().len(), 16);
    assert_eq!(idle_frames.borrow().last(), Some(&(256, true)));
}

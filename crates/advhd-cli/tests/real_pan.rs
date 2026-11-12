use std::cell::RefCell;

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
    // Motion at 23040 affects st02, not the still-associated NIN/st01;
    // HIN's 0x28 at 23061 starts only after that motion. This segment does
    // not exercise a moving, already-associated voice.
    assert_eq!(dynamic_updates, 0);
    println!(
        "pages={} noncentral_voices={noncentral_voices} dynamic_updates={dynamic_updates}",
        pages.len()
    );
}

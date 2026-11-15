use advhd_probe::{OpeningFiles, ProbeScope, SceneUpdate};
use std::cell::Cell;

#[test]
#[ignore = "requires licensed original opening archives"]
fn original_opening_clicks_timer106_and_property396_then_reaches_first_text() {
    let pending = Cell::new(None::<u64>);
    let clicked_timer = Cell::new(false);
    let clicked_property = Cell::new(false);
    let reached = Cell::new(None);
    let result = advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &OpeningFiles::from_env(),
        ProbeScope {
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            timer_input_enabled: true,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, _, render| {
            let frame = render();
            assert_eq!(
                (frame.width, frame.height, frame.argb.len()),
                (1280, 720, 1280 * 720)
            );
            reached.set(Some(wait.next_pc));
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait { pc, id, .. } if pc == 106 || pc == 396 => {
                    if pc == 106 {
                        clicked_timer.set(true);
                    } else {
                        clicked_property.set(true);
                    }
                    pending.set(Some(id));
                }
                SceneUpdate::PollAnimationWait { id, advance } if pending.get() == Some(id) => {
                    *advance = true;
                    pending.set(None);
                }
                _ => {}
            }
            true
        },
    );
    assert!(!result);
    assert!(clicked_timer.get() && clicked_property.get());
    assert_eq!(reached.get(), Some(2278));
}

//! Full original route. Requires local archives, local decoded last frames
//! (ADVHD_OP_FINAL_BGRA and ADVHD_ED02_FINAL_BGRA), and advhd-probe/lua-menu.
//! Run with `cargo test --release -p advhd-cli --features advhd-probe/lua-menu
//! --test real_iyo_route -- --ignored`.

use advhd_probe::{
    run_opening_scene_probe_with_lazy_frames, AudioEvent, Frame, OpeningFiles, ProbeScope,
    SceneUpdate,
};
use std::{cell::Cell, env, fs};

fn movie_final_frame(variable: &str) -> Frame {
    let path = env::var_os(variable)
        .unwrap_or_else(|| panic!("set {variable} to an original BGRA last frame"));
    let raw = fs::read(path).unwrap();
    assert_eq!(raw.len(), 1280 * 720 * 4);
    Frame {
        width: 1280,
        height: 720,
        argb: raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| i32::from_le_bytes(*pixel))
            .collect(),
    }
}

#[test]
#[ignore = "requires licensed archives, original decoded final movie frames and advhd-probe/lua-menu"]
fn original_iyo_route_selects_its_own_ending_and_returns_to_title() {
    let scope = ProbeScope {
        extended_stop: 0x35b36,
        follow_script_transfers: true,
        retain_history_checkpoints: false,
        delegate_audio_playback: true,
        timer_input_enabled: true,
        pna_input_enabled: true,
        window_effects_enabled: true,
        parallel_callbacks_enabled: true,
        phase_checkpoint_enabled: true,
        scene_phase_checkpoint_enabled: true,
        mixed_scene_phase_checkpoint_enabled: true,
        staged_scene_capture_enabled: true,
        parallel_skip_enabled: true,
        ..ProbeScope::through_composited_transitions()
    };
    let mut total_pages = 0;
    let mut chapters = [0; 13];
    let choice_confirmed = Cell::new(false);
    let visible_text = Cell::new(None);
    let mut text_polls = (0, 0);
    let mut animation_polls = (0, 0);
    let mut animation_transition = false;
    let mut ending_animation = false;
    let mut ended_animation_by_input = false;
    let mut transition_alive_after_input = false;
    let mut volume = Vec::new();
    let mut last_movie = None;
    let mut movies = Vec::new();
    let mut title = false;
    let mut completed_iyo = false;
    assert!(run_opening_scene_probe_with_lazy_frames(
        &OpeningFiles::from_env(),
        scope,
        |text, wait, can_continue, render| {
            assert!(can_continue, "production route was cut short at {wait:?}");
            total_pages += 1;
            if choice_confirmed.get() {
                let script = String::from_utf16(&text.script).unwrap();
                let chapter: usize = script.strip_prefix("IYO_").unwrap().parse().unwrap();
                let pages = &mut chapters[chapter - 1];
                if chapter == 1 && *pages == 0 {
                    assert_eq!((wait.from, wait.next_pc, text.line_id), (0xea, 0x10a, 1));
                }
                *pages += 1;
                let frame = render();
                assert_eq!(
                    (frame.width, frame.height, frame.argb.len()),
                    (1280, 720, 1280 * 720)
                );
            }
            true
        },
        |event| {
            if let AudioEvent::Volume {
                slot,
                base_volume,
                fade_ticks,
            } = event
            {
                volume.push((slot, base_volume, fade_ticks));
            }
        },
        |update| {
            match update {
                SceneUpdate::ParallelSkip(skip) => *skip = false,
                SceneUpdate::ParallelTextVisible { id, .. } => visible_text.set(Some(id)),
                SceneUpdate::PollParallelText {
                    id,
                    can_auto_advance,
                    advance,
                } => {
                    let polls = if text_polls.0 == id {
                        text_polls.1 + 1
                    } else {
                        1
                    };
                    text_polls = (id, polls);
                    *advance = visible_text.get() == Some(id)
                        && (can_auto_advance && polls >= 8 || polls >= 140);
                }
                SceneUpdate::TextWaitRemaining { id, .. } => text_polls = (id, 0),
                SceneUpdate::AnimationWait {
                    script,
                    pc,
                    id,
                    transition,
                    ..
                } => {
                    animation_polls = (id, 0);
                    animation_transition = transition.is_some();
                    ending_animation = (script, pc) == ("IYO_12", 0x1b94c);
                }
                SceneUpdate::AnimationPhase { id, transition, .. } => {
                    assert_eq!(animation_polls.0, id);
                    animation_transition = transition.is_some();
                }
                SceneUpdate::PollAnimationWait { id, advance } => {
                    assert_eq!(animation_polls.0, id);
                    animation_polls.1 += 1;
                    *advance =
                        animation_polls.1 >= 140 && (ending_animation || !animation_transition);
                    if *advance && ending_animation {
                        assert!(animation_transition);
                        ended_animation_by_input = true;
                    }
                }
                SceneUpdate::CapturedTransitionProgress {
                    pc: 0x1b8c5,
                    complete,
                    ..
                } if ended_animation_by_input && !complete => {
                    transition_alive_after_input = true;
                }
                SceneUpdate::Choice {
                    script,
                    pc,
                    options,
                    selection,
                    ..
                } => {
                    assert!(!choice_confirmed.replace(true));
                    assert_eq!((script, pc), ("CO_11_SELECT", 0xa9));
                    assert_eq!(
                        options.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                        [1, 2, 3, 4, 5]
                    );
                    *selection = Some(2);
                }
                SceneUpdate::MoviePrepare { resource } => last_movie = Some(resource.to_owned()),
                SceneUpdate::MoviePlay { pc, mode, last } => {
                    let resource = last_movie.take().expect("prepared original movie");
                    let variable = match (resource.as_str(), pc, mode) {
                        ("OP.cmv", 0x35ab3, 1) => "ADVHD_OP_FINAL_BGRA",
                        ("ED_02.cmv", 0x1bb1a, 2) => "ADVHD_ED02_FINAL_BGRA",
                        _ => panic!("unexpected movie {resource} at {pc:#x}, mode {mode}"),
                    };
                    *last = Some(movie_final_frame(variable));
                    movies.push(resource);
                }
                SceneUpdate::GalleryFlags { flags } => completed_iyo = flags.contains(&1009),
                SceneUpdate::TitleMenu {
                    completed_anna,
                    frame,
                } => {
                    assert!(!completed_anna);
                    assert!(completed_iyo);
                    assert_eq!((frame.width, frame.height), (1280, 720));
                    title = true;
                }
                _ => {}
            }
            true
        }
    ));
    assert!(title);
    assert!(ended_animation_by_input && transition_alive_after_input);
    assert_eq!(movies, ["OP.cmv", "ED_02.cmv"]);
    assert_eq!(total_pages, 9514);
    // Independent byte scan of the waiting 0x14 records in the sample archive.
    assert_eq!(
        chapters,
        [364, 255, 150, 46, 414, 444, 549, 550, 581, 583, 186, 362, 82]
    );
    assert_eq!(
        volume,
        [
            ("se01", 600, 1000),
            ("se01", 400, 1000),
            ("se01", 200, 1000),
            ("bgm01", 0, 500),
            ("bgm01", 1000, 500),
        ]
        .map(|(slot, base, fade)| (slot.to_owned(), base, fade))
    );
}

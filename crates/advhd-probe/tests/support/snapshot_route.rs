//! Local licensed-resource regression shared by the test and the CPU audit tool.
use advhd_probe::{Frame, OpeningFiles, ProbeScope, SceneUpdate, StoryEntry};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    time::Instant,
};

const START_PC: usize = 14394; // ANNA_1_11, line 69: first of the final twelve pages.
const LAST_PC: usize = 16036; // ANNA_1_11, line 80; the original next transfer is TITLE.

struct Snapshot {
    pc: usize,
    bytes: Vec<u8>,
    trace_start: usize,
    frame_start: usize,
}
struct Run {
    trace: Vec<String>,
    frames: Vec<Frame>,
    snapshots: Vec<Snapshot>,
    elapsed_ms: u128,
    pages: usize,
    render_calls: usize,
}

fn movie_frame(path: &Path, expected: &str) -> Frame {
    let data = std::fs::read(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&data)), expected);
    assert_eq!(&data[..8], b"ADVHDMF1");
    assert_eq!(data.len(), 20 + 1280 * 720 * 4);
    Frame {
        width: 1280,
        height: 720,
        argb: data[20..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| i32::from_le_bytes(*bytes))
            .collect(),
    }
}

struct Scenario<'a> {
    script: &'a str,
    capture_pcs: &'a [usize],
    stop_after_pages: Option<usize>,
    input_delay_polls: usize,
    render_repeats: usize,
    fresh_j11: bool,
    input_delay_at: Option<usize>,
}
const DEEP: Scenario<'static> = Scenario {
    script: "ANNA_1_11",
    capture_pcs: &[START_PC, LAST_PC],
    stop_after_pages: None,
    input_delay_polls: 0,
    render_repeats: 1,
    fresh_j11: false,
    input_delay_at: None,
};

fn run(
    files: &OpeningFiles,
    movies: Option<&[Frame; 2]>,
    resume: Option<&[u8]>,
    collect_at: usize,
    scenario: &Scenario<'_>,
) -> Run {
    let started = Instant::now();
    let collecting = Cell::new(false);
    let pages = Cell::new(0usize);
    let movie = Cell::new(0usize);
    let page_pc = Cell::new(0usize);
    let collected_pages = Cell::new(0usize);
    let render_calls = Cell::new(0usize);
    let input_polls = RefCell::new(std::collections::BTreeMap::<u64, usize>::new());
    let title = Cell::new(false);
    let trace = RefCell::new(Vec::new());
    let frames = RefCell::new(Vec::new());
    let snapshots = RefCell::new(Vec::new());
    let record = |line: String| {
        if collecting.get() {
            trace.borrow_mut().push(line);
        }
    };
    let complete = advhd_probe::run_scene_probe_with_state(
        files,
        ProbeScope {
            session_resource_cache: true,
            retain_history_checkpoints: false,
            delegate_audio_playback: true,
            follow_script_transfers: true,
            transferred_text_limit: None,
            extended_stop: 0x35b36,
            timer_input_enabled: true,
            pna_input_enabled: true,
            window_effects_enabled: true,
            parallel_callbacks_enabled: true,
            phase_checkpoint_enabled: true,
            scene_phase_checkpoint_enabled: scenario.fresh_j11,
            mixed_scene_phase_checkpoint_enabled: scenario.fresh_j11,
            staged_scene_capture_enabled: scenario.fresh_j11,
            parallel_skip_enabled: scenario.fresh_j11,
            ..ProbeScope::through_composited_transitions()
        },
        &StoryEntry::Opening,
        resume,
        |text, wait, can_continue, render| {
            pages.set(pages.get() + 1);
            page_pc.set(wait.next_pc);
            if pages.get().is_multiple_of(500) {
                eprintln!(
                    "SNAPSHOT_ROUTE pages={} elapsed_ms={}",
                    pages.get(),
                    started.elapsed().as_millis()
                );
            }
            assert!(can_continue, "unexpected bounded page {}", wait.next_pc);
            if collecting.get() {
                if scenario.script == "ANNA_1_11" && wait.next_pc == LAST_PC {
                    assert_eq!(wait.id, 9230);
                    assert_eq!(text.line_id, 80);
                }
                record(format!(
                    "T {:?} {} {} {} {} {:?}",
                    text.script, wait.from, wait.next_pc, wait.id, text.line_id, text.markup
                ));
                let frame = render();
                render_calls.set(render_calls.get() + 1);
                for _ in 1..scenario.render_repeats {
                    assert_eq!(
                        render().argb,
                        frame.argb,
                        "rendering must not advance animation or consume RNG"
                    );
                    render_calls.set(render_calls.get() + 1);
                }
                frames.borrow_mut().push(frame);
                collected_pages.set(collected_pages.get() + 1);
                if scenario.stop_after_pages == Some(collected_pages.get()) {
                    return false;
                }
            }
            true
        },
        |audio| record(format!("A {audio:?}")),
        |event| {
            match event {
                SceneUpdate::SnapshotOpportunity {
                    script,
                    next_pc,
                    capture,
                    ..
                } => {
                    *capture = script == scenario.script && scenario.capture_pcs.contains(&next_pc);
                }
                SceneUpdate::SnapshotBoundary {
                    next_pc, encode, ..
                } => {
                    if next_pc == collect_at {
                        collecting.set(true);
                    }
                    if resume.is_none() {
                        let bytes = encode().unwrap();
                        eprintln!(
                            "SNAPSHOT_ROUTE_CAPTURE pc={next_pc} bytes={} elapsed_ms={}",
                            bytes.len(),
                            started.elapsed().as_millis()
                        );
                        snapshots.borrow_mut().push(Snapshot {
                            pc: next_pc,
                            bytes,
                            trace_start: trace.borrow().len(),
                            frame_start: frames.borrow().len(),
                        });
                    }
                }
                SceneUpdate::PollParallelText {
                    id,
                    can_auto_advance,
                    advance,
                } => {
                    let count = {
                        let mut polls = input_polls.borrow_mut();
                        let count = polls.entry(id).or_default();
                        *count += 1;
                        *count
                    };
                    *advance = can_auto_advance
                        && (!collecting.get()
                            || scenario
                                .input_delay_at
                                .is_some_and(|pc| pc != page_pc.get())
                            || count > scenario.input_delay_polls);
                    record(format!("PT {id} {can_auto_advance} {}", *advance));
                }
                SceneUpdate::PollAnimationWait { id, advance } => {
                    *advance = false;
                    record(format!("PA {id}"));
                }
                SceneUpdate::ParallelSkip(skip) | SceneUpdate::ClickVoice(skip) => *skip = false,
                SceneUpdate::Choice {
                    script,
                    pc,
                    options,
                    selection,
                    ..
                } => {
                    assert_eq!((script, pc), ("CO_11_SELECT", 169));
                    assert!(options.iter().any(|(id, _)| *id == 1));
                    *selection = Some(1);
                }
                SceneUpdate::MoviePrepare { resource } => {
                    movie.set(match resource {
                        "OP.cmv" => 0,
                        "ED_01.cmv" => 1,
                        _ => panic!("unverified movie {resource}"),
                    });
                }
                SceneUpdate::MoviePlay { mode, last, .. } => {
                    assert_eq!(mode, if movie.get() == 0 { 1 } else { 2 });
                    *last = Some(
                        movies.expect("movie is outside the motion-only test prefix")[movie.get()]
                            .clone(),
                    );
                }
                SceneUpdate::Tick(delta) => record(format!("TICK {delta}")),
                SceneUpdate::EffectTick(delta) => record(format!("EFFECT {delta}")),
                SceneUpdate::AnimationTick(delta) => record(format!("ANIMATION {delta}")),
                SceneUpdate::WindowOpacity {
                    alphas,
                    open,
                    active,
                    close_name,
                } => record(format!(
                    "WINDOW {:?} {open} {active} {close_name}",
                    alphas.map(f32::to_bits)
                )),
                SceneUpdate::GalleryFlags { flags } => record(format!("FLAGS {flags:?}")),
                SceneUpdate::AnimationWait { script, pc, id, .. } => {
                    record(format!("B {script} {pc} {id}"))
                }
                SceneUpdate::AnimationWaitEnd { id } => record(format!("BE {id}")),
                SceneUpdate::ParallelTextVisible {
                    id,
                    parallel,
                    root_checkpoint,
                } => record(format!("PV {id} {parallel} {root_checkpoint}")),
                SceneUpdate::TextPageConsumed => record("CONSUMED".into()),
                SceneUpdate::ClearDialogue => record("CLEAR".into()),
                SceneUpdate::ClearTextHistory => record("CLEAR_HISTORY".into()),
                SceneUpdate::CheckpointAvailability(available) => {
                    record(format!("SAVE {available}"))
                }
                SceneUpdate::ShortcutRestrictions {
                    gestures_disabled,
                    data_disabled,
                } => record(format!("SHORTCUT {gestures_disabled} {data_disabled}")),
                SceneUpdate::TitleMenu {
                    completed_anna,
                    frame,
                } => {
                    assert!(collecting.get());
                    assert!(completed_anna);
                    record(format!("TITLE {completed_anna}"));
                    frames.borrow_mut().push(frame);
                    title.set(true);
                }
                _ => {}
            }
            true
        },
    );
    if let Some(count) = scenario.stop_after_pages {
        assert!(!complete && !title.get());
        assert_eq!(collected_pages.get(), count);
    } else {
        assert!(
            complete && title.get(),
            "the actual final page must continue to TITLE"
        );
    }
    Run {
        trace: trace.into_inner(),
        frames: frames.into_inner(),
        snapshots: snapshots.into_inner(),
        elapsed_ms: started.elapsed().as_millis(),
        pages: pages.get(),
        render_calls: render_calls.get(),
    }
}

fn write_run(directory: &Path, run: &Run) {
    std::fs::create_dir_all(directory).unwrap();
    std::fs::write(directory.join("trajectory.txt"), run.trace.join("\n")).unwrap();
    for (index, frame) in run.frames.iter().enumerate() {
        let bytes: Vec<_> = frame
            .argb
            .iter()
            .flat_map(|pixel| pixel.to_le_bytes())
            .collect();
        std::fs::write(directory.join(format!("frame-{index}.argb")), bytes).unwrap();
    }
}

/// Runs the original route once, then restores independently from two boundaries.
/// All rendered ARGB words, text metadata, audio commands, tick/input sequences,
/// window floats and the actual TITLE terminal event must match their suffix.
pub fn validate(files: &OpeningFiles, op: &Path, ed: &Path, artifacts: Option<&Path>) {
    let movies = [
        movie_frame(
            op,
            "181cdfe83464f21d73c4c3881b05e514f4070c7196946f379a66c542b5648e2c",
        ),
        movie_frame(
            ed,
            "91a1083596590bcf949f56cee2986f66c562c00cba4af9dda807477fc7c487b1",
        ),
    ];
    let baseline = run(files, Some(&movies), None, START_PC, &DEEP);
    assert_eq!(baseline.pages, 9231);
    assert_eq!(baseline.frames.len(), 13); // Twelve actual text pages and TITLE.
    assert_eq!(baseline.snapshots.len(), 2);
    if let Some(directory) = artifacts {
        write_run(&directory.join("baseline"), &baseline);
    }
    for snapshot in &baseline.snapshots {
        let restored = run(
            files,
            Some(&movies),
            Some(&snapshot.bytes),
            snapshot.pc,
            &DEEP,
        );
        assert_eq!(
            restored.trace,
            baseline.trace[snapshot.trace_start..],
            "trajectory at {}",
            snapshot.pc
        );
        let expected_frames = &baseline.frames[snapshot.frame_start..];
        assert_eq!(restored.frames.len(), expected_frames.len());
        for (index, (actual, expected)) in restored.frames.iter().zip(expected_frames).enumerate() {
            assert_eq!(
                (actual.width, actual.height),
                (expected.width, expected.height)
            );
            assert_eq!(
                actual.argb, expected.argb,
                "ARGB frame {index} at {}",
                snapshot.pc
            );
        }
        assert_eq!(restored.pages, if snapshot.pc == START_PC { 12 } else { 1 });
        eprintln!("SNAPSHOT_ROUTE_VERIFIED pc={} bytes={} baseline_ms={} restore_ms={} pages={} frames={} trace_records={}", snapshot.pc, snapshot.bytes.len(), baseline.elapsed_ms, restored.elapsed_ms, restored.pages, restored.frames.len(), restored.trace.len());
        if let Some(directory) = artifacts {
            write_run(
                &directory.join(format!("restored-{}", snapshot.pc)),
                &restored,
            );
            std::fs::write(
                directory.join(format!("core-{}.snap", snapshot.pc)),
                &snapshot.bytes,
            )
            .unwrap();
            std::fs::write(directory.join(format!("metrics-{}.txt", snapshot.pc)), format!("baseline_ms={}\nrestore_ms={}\nbytes={}\npages={}\nframes={}\ntrace_records={}\n", baseline.elapsed_ms, restored.elapsed_ms, snapshot.bytes.len(), restored.pages, restored.frames.len(), restored.trace.len())).unwrap();
        }
    }
}

/// CO_01's moving-background checkpoint: equal logical tick/input schedules must
/// match even with repeated renders; different input delays may change samples.
pub fn validate_opening_motion(files: &OpeningFiles, artifacts: Option<&Path>) {
    // The tested prefix ends before movie playback; requesting one is an error.
    let mut immediate = None;
    for delay in [0usize, 13] {
        let scenario = Scenario {
            script: "CO_01",
            capture_pcs: &[20846],
            stop_after_pages: Some(9),
            input_delay_polls: delay,
            render_repeats: 1,
            fresh_j11: false,
            input_delay_at: None,
        };
        let baseline = run(files, None, None, 20846, &scenario);
        assert_eq!(baseline.snapshots.len(), 1);
        assert_eq!(baseline.frames.len(), 9);
        let snapshot = &baseline.snapshots[0];
        let restored = run(
            files,
            None,
            Some(&snapshot.bytes),
            20846,
            &Scenario {
                render_repeats: 3,
                ..scenario
            },
        );
        assert_eq!(
            restored.trace, baseline.trace,
            "equal logical input schedule at delay {delay}"
        );
        assert_eq!(restored.frames.len(), 9);
        for (index, (left, right)) in baseline.frames.iter().zip(&restored.frames).enumerate() {
            assert_eq!(
                left.argb, right.argb,
                "motion page {index}, input delay {delay}"
            );
        }
        let hashes: Vec<_> = baseline
            .frames
            .iter()
            .map(|frame| {
                let bytes: Vec<_> = frame
                    .argb
                    .iter()
                    .flat_map(|pixel| pixel.to_le_bytes())
                    .collect();
                format!("{:x}", Sha256::digest(bytes))
            })
            .collect();
        let ticks = baseline
            .trace
            .iter()
            .filter(|line| {
                line.starts_with("EFFECT ")
                    || line.starts_with("TICK ")
                    || line.starts_with("ANIMATION ")
            })
            .count();
        eprintln!("SNAPSHOT_MOTION_VERIFIED delay_polls={delay} bytes={} baseline_ms={} restore_ms={} trace_records={} ticks={ticks} baseline_render_calls={} restored_render_calls={} hashes={hashes:?}", snapshot.bytes.len(), baseline.elapsed_ms, restored.elapsed_ms, baseline.trace.len(), baseline.render_calls, restored.render_calls);
        if let Some(directory) = artifacts {
            write_run(
                &directory.join(format!("motion-{delay}-baseline")),
                &baseline,
            );
            write_run(
                &directory.join(format!("motion-{delay}-restored")),
                &restored,
            );
        }
        if let Some(first) = &immediate {
            let first: &Vec<String> = first;
            assert_eq!(
                first[0], hashes[0],
                "initial checkpoint is independent of future input delay"
            );
            assert_ne!(
                first[1..5],
                hashes[1..5],
                "different logical input times sample the active animation differently"
            );
            assert_eq!(
                first[6..],
                hashes[6..],
                "samples converge after the active animation ends"
            );
        } else {
            immediate = Some(hashes);
        }
    }
}

/// Fresh J11 first-text snapshot, including the 30-second st01 position track
/// created at PC4449. Delay only the sixth page to isolate its next-page sample.
pub fn validate_fresh_j11(files: &OpeningFiles, artifacts: Option<&Path>) {
    let mut immediate = None;
    for delay in [0usize, 13] {
        let scenario = Scenario {
            script: "CO_01",
            capture_pcs: &[2278],
            stop_after_pages: Some(9),
            input_delay_polls: delay,
            render_repeats: 1,
            fresh_j11: true,
            input_delay_at: Some(4569),
        };
        let baseline = run(files, None, None, 2278, &scenario);
        assert_eq!(baseline.snapshots.len(), 1);
        assert_eq!(baseline.pages, 9);
        let snapshot = &baseline.snapshots[0];
        let restored = run(
            files,
            None,
            Some(&snapshot.bytes),
            2278,
            &Scenario {
                render_repeats: 3,
                ..scenario
            },
        );
        assert_eq!(
            restored.trace, baseline.trace,
            "J11 equal logical input schedule at delay {delay}"
        );
        assert_eq!(restored.frames.len(), 9);
        for (index, (left, right)) in baseline.frames.iter().zip(&restored.frames).enumerate() {
            assert_eq!(
                left.argb, right.argb,
                "J11 page {index}, input delay {delay}"
            );
        }
        let hashes: Vec<_> = baseline
            .frames
            .iter()
            .map(|frame| {
                let bytes: Vec<_> = frame
                    .argb
                    .iter()
                    .flat_map(|pixel| pixel.to_le_bytes())
                    .collect();
                format!("{:x}", Sha256::digest(bytes))
            })
            .collect();
        let ticks = baseline
            .trace
            .iter()
            .filter(|line| {
                line.starts_with("EFFECT ")
                    || line.starts_with("TICK ")
                    || line.starts_with("ANIMATION ")
            })
            .count();
        eprintln!("SNAPSHOT_J11_VERIFIED delay_polls={delay} bytes={} baseline_ms={} restore_ms={} trace_records={} ticks={ticks} baseline_render_calls={} restored_render_calls={} hashes={hashes:?}", snapshot.bytes.len(), baseline.elapsed_ms, restored.elapsed_ms, baseline.trace.len(), baseline.render_calls, restored.render_calls);
        if let Some(directory) = artifacts {
            write_run(&directory.join(format!("j11-{delay}-baseline")), &baseline);
            write_run(&directory.join(format!("j11-{delay}-restored")), &restored);
        }
        if let Some(first) = &immediate {
            let first: &Vec<String> = first;
            assert_eq!(
                first[..6],
                hashes[..6],
                "the delay is applied only after page six"
            );
            assert_ne!(
                first[6], hashes[6],
                "page seven samples the 30-second active position track"
            );
            assert_eq!(first[7..], hashes[7..], "page eight replaces that layer");
        } else {
            immediate = Some(hashes);
        }
    }
}

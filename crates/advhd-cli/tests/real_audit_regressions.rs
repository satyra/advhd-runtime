//! Constructed instruction sequences in licensed archives; never original story evidence.
use advhd_archive::WillV2Archive;
use advhd_probe::{OpeningFiles, ProbeScope, SceneUpdate};
use advhd_script::Footer8Envelope;
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const INSERT: usize = 2281;

struct Fixture {
    files: OpeningFiles,
    root: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_file(self.root.join("AdvHD.cmv")).unwrap();
        fs::remove_file(self.root.join("Rio.arc")).unwrap();
        fs::remove_dir(&self.root).unwrap();
    }
}
fn encoded(body: &[u8]) -> Vec<u8> {
    body.iter()
        .map(|b| b.rotate_left(2))
        .chain([0; 8])
        .collect()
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
    let mut out = (entries.len() as u32).to_le_bytes().to_vec();
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(index);
    out.extend(payload);
    out
}
fn fixture(name: &str, mut block: Vec<u8>, child: Option<Vec<u8>>) -> Fixture {
    let mut files = OpeningFiles::from_env();
    let bytes = fs::read(&files.opening).unwrap();
    let arc = WillV2Archive::parse(&bytes).unwrap();
    let mut entries: Vec<_> = arc
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    let entry = entries
        .iter_mut()
        .find(|(n, _)| n.eq_ignore_ascii_case("CO_01.ws2"))
        .unwrap();
    let mut body: Vec<_> = Footer8Envelope::split_raw(&entry.1)
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    block.extend(text(60000, "Audit complete"));
    block.push(0xff);
    body[INSERT..3301].fill(0);
    let transfer = b"\x07AUDIT_ROOT\0";
    body[INSERT..INSERT + transfer.len()].copy_from_slice(transfer);
    if name == "e6-long-idle" || name == "long-e6" {
        body.truncate(INSERT + transfer.len());
        body.push(0xff);
    }
    if name == "e6-unpaced-cancel" {
        body.truncate(INSERT);
        body.extend_from_slice(&block);
    }
    entry.1 = encoded(&body);
    if name == "e6-long-idle" || name == "long-e6" {
        entries.retain(|(name, _)| name.eq_ignore_ascii_case("CO_01.ws2"));
    }
    entries.push(("AUDIT_ROOT.ws2".into(), encoded(&block)));
    let opening = pack(&entries);
    let calls = fs::read(&files.calls).unwrap();
    let arc = WillV2Archive::parse(&calls).unwrap();
    let mut entries: Vec<_> = arc
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    if let Some(child) = child {
        entries.push(("AUDIT_CHILD.ws2".into(), encoded(&child)));
    }
    let calls = pack(&entries);
    let root = std::env::temp_dir().join(format!(
        "advhd-audit-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("AdvHD.cmv"), &opening).unwrap();
    fs::write(root.join("Rio.arc"), &calls).unwrap();
    if let Some(dir) = std::env::var_os("ADVHD_AUDIT_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        fs::write(dir.join(format!("{name}-opening.arc")), &opening).unwrap();
        fs::write(dir.join(format!("{name}-calls.arc")), &calls).unwrap();
    }
    files.opening = root.join("AdvHD.cmv");
    files.calls = root.join("Rio.arc");
    Fixture { files, root }
}
fn text(line: u32, message: &str) -> Vec<u8> {
    let mut b = vec![0x14];
    b.extend(line.to_le_bytes());
    b.extend(b"char\0");
    b.extend(message.as_bytes());
    b.extend(b"%K%P\0\0");
    b
}
fn timer(name: &[u8], seconds: f32) -> Vec<u8> {
    let mut b = vec![0x11];
    b.extend(name);
    b.extend([0, 0]);
    b.extend(seconds.to_le_bytes());
    b.push(0x12);
    b.extend(name);
    b.extend([0, 0, 0]);
    b
}
fn transition(seconds: f32, mode: u8) -> Vec<u8> {
    let mut b = vec![0x65];
    b.extend(36i16.to_le_bytes());
    b.push(0);
    b.extend(seconds.to_le_bytes());
    b.extend(0f32.to_le_bytes());
    b.extend([mode, 0]);
    b
}
fn pna(layer: &str, seconds: f32, mode: u8) -> Vec<u8> {
    let mut b = vec![0x34];
    b.extend(layer.as_bytes());
    b.extend(b"\0ANA039A.PNA\0\x01\x01");
    for (frame, fraction) in [(0i16, 0f32), (1, 0.25), (2, 0.5), (3, 0.75)] {
        b.push(0x51);
        b.extend(layer.as_bytes());
        b.extend(b"\0AUDIT\0");
        b.extend(frame.to_le_bytes());
        b.extend(fraction.to_le_bytes());
        b.push(0);
    }
    b.push(0x52);
    b.extend(layer.as_bytes());
    b.extend(b"\0AUDIT\0");
    b.extend(seconds.to_le_bytes());
    b.extend(0i16.to_le_bytes());
    b.extend(0f32.to_le_bytes());
    b.extend([mode, 0]);
    b
}
fn run(
    f: &Fixture,
    scope: ProbeScope,
    mut observe: impl FnMut(SceneUpdate<'_>),
    expected_child: bool,
) -> u64 {
    let started = Cell::new(false);
    let elapsed = Cell::new(0u64);
    let done = Cell::new(false);
    let child = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &f.files,
        scope,
        |t, _, _, _| {
            let message = String::from_utf16(&t.markup.text).unwrap();
            if message == "Audit complete" {
                done.set(true);
                return false;
            }
            if message == "Child" {
                assert_eq!(String::from_utf16(&t.script).unwrap(), "AUDIT_CHILD");
                child.set(true);
            }
            started.set(true);
            true
        },
        |_| {},
        |e| {
            if started.get() {
                if let SceneUpdate::Tick(d)
                | SceneUpdate::EffectTick(d)
                | SceneUpdate::AnimationTick(d) = &e
                {
                    elapsed.set(elapsed.get() + u64::from(*d));
                }
            }
            // The test makes each actual input request; it never completes clocks itself.
            let mut e = e;
            if let SceneUpdate::PollParallelText { advance, .. } = &mut e {
                **advance = true;
            }
            observe(e);
            true
        }
    ));
    assert!(done.get());
    assert_eq!(child.get(), expected_child);
    elapsed.get()
}
fn scope() -> ProbeScope {
    ProbeScope {
        retain_history_checkpoints: false,
        delegate_audio_playback: true,
        transferred_text_limit: Some(1000),
        ..ProbeScope::through_composited_transitions()
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn long_timer_pna_and_transition_finish_from_their_own_clocks() {
    for (name, block) in [
        ("long-timer", timer(b"audit", 20.0)),
        ("long-pna", pna("st03", 20.0, 1)),
        (
            "long-transition",
            [vec![0x64, 0], transition(20.0, 2)].concat(),
        ),
    ] {
        let f = fixture(name, block, None);
        let ms = run(&f, scope(), |_| {}, false);
        assert!(ms >= 20000, "{name}: {ms}");
    }
}
#[test]
#[ignore = "requires licensed original archives"]
fn simultaneous_pna_completions_and_unrelated_earlier_completion_keep_target_wait() {
    for (name, first) in [("pna-same", 0.08), ("pna-earlier", 0.032)] {
        for enabled in [false, true] {
            let f = fixture(
                name,
                [pna("st03", first, 0), pna("st04", 0.08, 1)].concat(),
                None,
            );
            let ms = run(
                &f,
                ProbeScope {
                    pna_input_enabled: enabled,
                    ..scope()
                },
                |_| {},
                false,
            );
            assert!(ms >= 80, "{name}: {ms}");
        }
    }
}
#[test]
#[ignore = "requires licensed original archives"]
fn ordinary_child_text_keeps_its_identity_and_read_line_table() {
    let mut child = text(60001, "Child");
    child.push(5);
    let f = fixture("child-text", b"\x04AUDIT_CHILD\0".to_vec(), Some(child));
    run(&f, scope(), |_| {}, true);
}

#[test]
#[ignore = "requires licensed original archives"]
fn missing_capture_does_not_publish_a_controller_start() {
    // Effect 0 with zero duration clears the retained capture marker.
    let mut clear = transition(0.0, 2);
    clear[1..3].copy_from_slice(&0i16.to_le_bytes());
    let f = fixture(
        "transition-no-capture",
        [clear, transition(1.0, 2)].concat(),
        None,
    );
    let first_text = Cell::new(false);
    let clear_picture = Cell::new(0);
    // Initial original opening uses effect0; only this fixture requests captured effect36.
    run(
        &f,
        scope(),
        |e| {
            if matches!(e, SceneUpdate::CapturedTransitionStart { .. }) {
                first_text.set(true);
            }
            if matches!(
                e,
                SceneUpdate::Picture {
                    pc: 0,
                    fade: None,
                    ..
                }
            ) {
                clear_picture.set(clear_picture.get() + 1);
            }
        },
        false,
    );
    assert!(
        !first_text.get(),
        "missing capture published a captured controller"
    );
    assert_eq!(
        clear_picture.get(),
        1,
        "zero-duration effect lost its immediate picture"
    );
}

#[test]
#[ignore = "requires licensed original archives"]
fn zero_duration_captured_effect_reports_no_controller_start() {
    let f = fixture(
        "captured-zero-new",
        [vec![0x64, 0], transition(0.0, 2)].concat(),
        None,
    );
    let observed = Cell::new(0);
    run(
        &f,
        scope(),
        |event| match event {
            SceneUpdate::CapturedTransitionStart { .. } => {
                panic!("zero-duration clear started a controller")
            }
            SceneUpdate::UnstartedCapturedTransition { pc } => {
                assert_eq!(pc, 2);
                observed.set(observed.get() + 1);
            }
            _ => {}
        },
        false,
    );
    assert_eq!(observed.get(), 1);
}

fn parallel(cancel_transition: bool) -> Vec<u8> {
    let mut b = if cancel_transition {
        [vec![0x64, 0], transition(2.0, 0)].concat()
    } else {
        vec![]
    };
    let e6 = b.len();
    b.push(0xe6);
    b.extend([0; 8]);
    b.push(0x0b);
    b.extend(3500u16.to_le_bytes());
    b.push(1);
    b.extend(timer(b"child", if cancel_transition { 0.5 } else { 0.032 }));
    let split = b.len();
    b.push(0x0b);
    b.extend(3501u16.to_le_bytes());
    b.push(1);
    let end = b.len();
    b[e6 + 1..e6 + 5].copy_from_slice(&(split as u32).to_le_bytes());
    b[e6 + 5..e6 + 9].copy_from_slice(&(end as u32).to_le_bytes());
    b.extend(timer(b"root", if cancel_transition { 0.032 } else { 0.16 }));
    b
}

#[test]
#[ignore = "requires licensed original archives"]
fn parallel_idle_ticks_do_not_exhaust_the_script_dispatch_budget() {
    for (name, seconds) in [("e6-long-idle", 3600f32), ("long-e6", 180f32)] {
        let mut block = parallel(false);
        for name in [b"child".as_slice(), b"root".as_slice()] {
            let start = block
                .windows(name.len() + 1)
                .position(|bytes| bytes[0] == 0x11 && &bytes[1..] == name)
                .unwrap();
            let duration = start + 1 + name.len() + 2;
            block[duration..duration + 4].copy_from_slice(&seconds.to_le_bytes());
        }
        let f = fixture(name, block, None);
        let tail = Cell::new(false);
        let elapsed = run(
            &f,
            scope(),
            |event| {
                if let SceneUpdate::GalleryFlags { flags } = event {
                    tail.set(tail.get() || flags.contains(&3501));
                }
            },
            false,
        );
        assert!(tail.get());
        assert!(elapsed >= (seconds * 1000.0) as u64);
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn disabled_pna_wait_remains_cancellable_without_inventing_a_frame() {
    for mode in [1, 2] {
        let mut block = pna("st03", 0.08, mode);
        let enabled = 1 + "st03".len() + 1 + "ANA039A.PNA".len() + 1;
        block[enabled] = 0;
        let f = fixture("pna-disabled", block, None);
        let armed = Cell::new(false);
        let polls = Cell::new(0);
        let motion = Cell::new(0);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &f.files,
            ProbeScope {
                pna_input_enabled: false,
                ..scope()
            },
            |text, _, _, _| {
                assert_ne!(
                    String::from_utf16(&text.markup.text).unwrap(),
                    "Audit complete"
                );
                armed.set(true);
                true
            },
            |_| {},
            |event| {
                if armed.get() {
                    match event {
                        SceneUpdate::PollCancellation => {
                            polls.set(polls.get() + 1);
                            if polls.get() == 8 {
                                return false;
                            }
                        }
                        SceneUpdate::Motion { .. } => motion.set(motion.get() + 1),
                        SceneUpdate::PollParallelText { advance, .. } => *advance = true,
                        _ => {}
                    }
                }
                true
            }
        ));
        assert_eq!(polls.get(), 8);
        assert_eq!(motion.get(), 0);
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn unpaced_parallel_idle_checks_cancellation_without_a_replay_tick() {
    let mut block = parallel(false);
    for offset in [1, 5] {
        let relative = u32::from_le_bytes(block[offset..offset + 4].try_into().unwrap());
        block[offset..offset + 4].copy_from_slice(&(relative + INSERT as u32).to_le_bytes());
    }
    for name in [b"child".as_slice(), b"root".as_slice()] {
        let start = block
            .windows(name.len() + 1)
            .position(|bytes| bytes[0] == 0x11 && &bytes[1..] == name)
            .unwrap();
        let duration = start + 1 + name.len() + 2;
        block[duration..duration + 4].copy_from_slice(&3600f32.to_le_bytes());
    }
    let f = fixture("e6-unpaced-cancel", block, None);
    let armed = Cell::new(false);
    let polls = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &f.files,
        ProbeScope {
            timer_input_enabled: false,
            pna_input_enabled: false,
            ..scope()
        },
        |_, _, _, _| {
            armed.set(true);
            true
        },
        |_| {},
        |event| {
            if armed.get() {
                match event {
                    SceneUpdate::PollCancellation => {
                        polls.set(polls.get() + 1);
                        return polls.get() < 8;
                    }
                    SceneUpdate::Tick(_)
                    | SceneUpdate::AnimationTick(_)
                    | SceneUpdate::EffectTick(_) => {
                        panic!("legacy unpaced fixture unexpectedly emitted a replay tick")
                    }
                    SceneUpdate::PollParallelText { advance, .. } => *advance = true,
                    _ => {}
                }
            }
            true
        }
    ));
    assert_eq!(polls.get(), 8);
}

#[test]
#[ignore = "requires licensed original archives"]
fn parallel_cancel_retires_host_transition_and_skip_selects_only_tail() {
    let f = fixture("e6-cancel", parallel(true), None);
    let canceled = Cell::new(0);
    run(
        &f,
        scope(),
        |e| {
            if matches!(e, SceneUpdate::TransitionCanceled { .. }) {
                canceled.set(canceled.get() + 1)
            }
        },
        false,
    );
    assert_eq!(canceled.get(), 1);
    for skip in [false, true] {
        let f = fixture(
            if skip { "e6-skip" } else { "e6-normal" },
            parallel(false),
            None,
        );
        let prefix = Cell::new(false);
        let tail = Cell::new(false);
        let queries = Cell::new(0);
        run(
            &f,
            ProbeScope {
                parallel_skip_enabled: true,
                ..scope()
            },
            |e| match e {
                SceneUpdate::ParallelSkip(active) => {
                    queries.set(queries.get() + 1);
                    *active = skip;
                }
                SceneUpdate::GalleryFlags { flags } => {
                    if flags.contains(&3500) {
                        prefix.set(true);
                    }
                    if flags.contains(&3501) {
                        tail.set(true);
                    }
                }
                _ => {}
            },
            false,
        );
        assert_eq!(queries.get(), 1);
        assert_eq!(prefix.get(), !skip);
        assert!(tail.get());
    }
}

#[test]
#[ignore = "requires licensed original archives"]
fn movie_preparation_cancel_is_a_normal_stop() {
    let f = fixture(
        "movie-cancel",
        b"\x35movie\0OP.cmv\0\x01\x01\x01".to_vec(),
        None,
    );
    let canceled = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &f.files,
        scope(),
        |_, _, _, _| true,
        |_| {},
        |e| {
            if matches!(e, SceneUpdate::MoviePrepare { .. }) {
                canceled.set(true);
                return false;
            }
            true
        }
    ));
    assert!(canceled.get());
}

#[test]
#[ignore = "requires licensed original archives; constructed long story"]
fn unbounded_story_crosses_the_old_route_page_limit() {
    let mut body = Vec::new();
    for line in 0..8345 {
        body.extend(text(line, "Story page"));
    }
    let f = fixture("long-story", body, None);
    run(
        &f,
        ProbeScope {
            extended_stop: 3301,
            transferred_text_limit: None,
            follow_script_transfers: true,
            ..scope()
        },
        |_| {},
        false,
    );
}

#[test]
#[ignore = "requires licensed original archives; original IYO movie operands"]
fn iyo_movie_reaches_the_host_with_original_parameters() {
    let f = fixture(
        "iyo-movie",
        b"\x35movie\0ED_02.cmv\0\x01\x01\x01\x3amovie\0\x00\x02".to_vec(),
        None,
    );
    let prepared = Cell::new(false);
    let played = Cell::new(false);
    run(
        &f,
        scope(),
        |e| match e {
            SceneUpdate::MoviePrepare { resource } => {
                assert_eq!(resource, "ED_02.cmv");
                prepared.set(true);
            }
            SceneUpdate::MoviePlay { mode, last, .. } => {
                assert!(prepared.get());
                assert_eq!(mode, 2);
                *last = Some(advhd_probe::Frame {
                    width: 1280,
                    height: 720,
                    argb: vec![0xff102030_u32 as i32; 1280 * 720],
                });
                played.set(true);
            }
            _ => {}
        },
        false,
    );
    assert!(played.get());
}

#[test]
#[ignore = "requires licensed original archives; original IYO asynchronous rotation operands"]
fn iyo_rotation_continues_text_before_its_transition_finishes() {
    let mut rotation = transition(0.3, 0);
    rotation[1..3].copy_from_slice(&30_i16.to_le_bytes());
    let f = fixture(
        "iyo-rotation",
        [
            vec![0x64, 0],
            rotation,
            text(1, "During rotation"),
            timer(b"after_rotation", 0.5),
        ]
        .concat(),
        None,
    );
    let started = Cell::new(false);
    let complete = Cell::new(false);
    let during = Cell::new(false);
    let samples = Cell::new(0);
    let done = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &f.files,
        ProbeScope {
            scene_phase_checkpoint_enabled: true,
            ..scope()
        },
        |text, _, can_continue, _| {
            let message = String::from_utf16(&text.markup.text).unwrap();
            if message == "During rotation" {
                assert!(started.get() && !complete.get() && can_continue);
                during.set(true);
            }
            if message == "Audit complete" {
                assert!(complete.get());
                done.set(true);
                return false;
            }
            true
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::CapturedTransitionStart { effect, .. } => {
                    assert!(matches!(
                        effect,
                        advhd_probe::CapturedTransition::RotationTrail
                    ));
                    started.set(true);
                }
                SceneUpdate::CapturedTransitionProgress {
                    complete: finished,
                    progress,
                    ..
                } => {
                    if progress > 0.0 && progress < 1.0 {
                        samples.set(samples.get() + 1);
                    }
                    complete.set(finished);
                }
                SceneUpdate::PollParallelText { advance, .. } => *advance = true,
                _ => {}
            }
            true
        },
    ));
    assert!(during.get() && done.get() && samples.get() > 0);
}

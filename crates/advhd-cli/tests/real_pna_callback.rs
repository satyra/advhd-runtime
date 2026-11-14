use advhd_archive::WillV2Archive;
use advhd_probe::{Frame, OpeningFiles, ProbeScope, SceneUpdate};
use advhd_script::native_movie::{MovieLoadParameters, MovieStartParameters};
use advhd_script::native_pna::{PnaKeyParameters, PnaPlayParameters};
use advhd_script::Footer8Envelope;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
};

struct Fixture(PathBuf);
static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn position_animation(layer: &[u8], name: &[u8], x: f32, seconds: f32) -> Vec<u8> {
    use advhd_script::native_animation::AnimationParameters;
    let mut bytes = vec![0x47];
    bytes.extend(layer);
    bytes.push(0);
    bytes.extend(name);
    bytes.push(0);
    bytes.extend(1u16.to_le_bytes()); // Group 1: relative position XY.
    bytes.extend([0, 0]); // Linear curve, all six numeric fields direct.
    for value in [x, 0.0, 0.0, 0.0, seconds] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0i16.to_le_bytes());
    bytes.extend(0.0f32.to_le_bytes());
    assert_eq!(
        AnimationParameters::parse(&bytes[1..]).unwrap(),
        AnimationParameters {
            layer_name: layer,
            animation_name: name,
            group: 1,
            curve: 0,
            indirect_mask: 0,
            values: [x, 0.0, 0.0, 0.0],
            duration_seconds: seconds,
            repeat: 0,
            delay_seconds: 0.0,
        }
    );
    bytes
}

fn animation_wait(layer: &[u8], name: &[u8], mode: u8) -> Vec<u8> {
    use advhd_script::native_animation::AnimationWaitParameters;
    let mut bytes = vec![0x48];
    bytes.extend(layer);
    bytes.push(0);
    bytes.extend(name);
    bytes.push(0);
    bytes.extend(0i16.to_le_bytes());
    bytes.extend([mode, 0, 0]); // Repeat override, flag and callback all zero.
    assert_eq!(
        AnimationWaitParameters::parse(&bytes[1..]).unwrap(),
        AnimationWaitParameters {
            layer_name: layer,
            animation_name: name,
            repeat_override: 0,
            wait_mode: mode,
            flag: 0,
            callback: b"",
        }
    );
    bytes
}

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
fn pna_play(animation: &[u8], seconds: f32) -> Vec<u8> {
    pna_play_on(b"st02", animation, seconds)
}

fn pna_play_on(layer: &[u8], animation: &[u8], seconds: f32) -> Vec<u8> {
    let mut bytes = vec![0x52];
    bytes.extend(layer);
    bytes.push(0);
    bytes.extend(animation);
    bytes.push(0);
    bytes.extend(seconds.to_le_bytes());
    bytes.extend(0i16.to_le_bytes());
    bytes.extend(0.0f32.to_le_bytes());
    bytes.extend([1, 0]);
    let parsed = PnaPlayParameters::parse(&bytes[1..]).unwrap();
    assert_eq!(
        (
            parsed.layer,
            parsed.animation,
            parsed.duration,
            parsed.repeats,
            parsed.delay,
            parsed.mode,
            parsed.callback
        ),
        (layer, animation, seconds, 0, 0.0, 1, b"".as_slice())
    );
    bytes
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_file(self.0.join("AdvHD.cmv")).unwrap();
        fs::remove_file(self.0.join("Rio.arc")).unwrap();
        if self.0.join("Script.arc").is_file() {
            fs::remove_file(self.0.join("Script.arc")).unwrap();
        }
        fs::remove_dir(&self.0).unwrap();
    }
}

fn fixture(autoremove: bool) -> (OpeningFiles, Fixture, usize) {
    fixture_variant(autoremove, FixtureKind::None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FixtureKind {
    None,
    BeforeText,
    DuringText,
    Movie,
    PnaDuringText,
    PnaBeforeText,
    PnaInputDuringText,
    PnaInputBeforeText,
    AnimationDuringText,
    AnimationBeforeText,
    AnimationBeforeTextEarly,
    AnimationDuringTextEarly,
    ParallelCallbackImmediate,
    ParallelCallbackTimer,
    ParallelPhaseTimer,
    CallbackCreatesParallelTimer,
    CallbackCreatesParallelText,
    CrossOldShake,
    CrossStopShake,
    CrossStopShakeText,
    CrossOldShakeTimer,
    CrossOldTransition,
    CrossNewShake,
    ScenePhaseShake,
    ScenePhaseTransitionAsync,
    MixedTextTransitionFirst,
    MixedTextShakeFirst,
    MixedInnerAnimation,
    MixedActiveCapture,
    PreloadedCaptureControl,
    MixedUnverifiedRecapture,
    StagedRecaptureText,
    StagedRecaptureInner,
    StagedRecaptureTwice,
    StagedShakeOnlyInner,
    CrossNewTransition,
    CrossWindow,
    CrossWindowNoYield,
}

fn fixture_variant(autoremove: bool, timer: FixtureKind) -> (OpeningFiles, Fixture, usize) {
    let fixture_kind = timer;
    let recapture = matches!(
        timer,
        FixtureKind::StagedRecaptureText
            | FixtureKind::StagedRecaptureInner
            | FixtureKind::StagedRecaptureTwice
    );
    let scene_shake = timer == FixtureKind::ScenePhaseShake;
    let active_capture = timer == FixtureKind::MixedActiveCapture;
    let unverified_recapture = timer == FixtureKind::MixedUnverifiedRecapture;
    let preload_capture = recapture
        || matches!(
            timer,
            FixtureKind::MixedActiveCapture | FixtureKind::PreloadedCaptureControl
        );
    let mixed = match timer {
        FixtureKind::MixedTextTransitionFirst => Some((8.0f32, 6.0f32, false)),
        FixtureKind::MixedTextShakeFirst => Some((6.0f32, 8.0f32, false)),
        FixtureKind::MixedInnerAnimation => Some((6.0f32, 4.0f32, true)),
        FixtureKind::StagedShakeOnlyInner => Some((8.0f32, 6.0f32, true)),
        FixtureKind::MixedActiveCapture => Some((8.0f32, 6.0f32, false)),
        FixtureKind::MixedUnverifiedRecapture => Some((8.0f32, 6.0f32, false)),
        FixtureKind::StagedRecaptureText
        | FixtureKind::StagedRecaptureInner
        | FixtureKind::StagedRecaptureTwice => Some((8.0f32, 6.0f32, false)),
        _ => None,
    };
    let scene_async =
        timer == FixtureKind::ScenePhaseTransitionAsync || mixed.is_some() || preload_capture;
    let scene_static = scene_shake || scene_async;
    let timer = if scene_shake {
        FixtureKind::CrossNewShake
    } else if scene_async {
        FixtureKind::CrossNewTransition
    } else {
        timer
    };
    let cross = matches!(
        timer,
        FixtureKind::CrossOldShake
            | FixtureKind::CrossStopShake
            | FixtureKind::CrossStopShakeText
            | FixtureKind::CrossOldTransition
            | FixtureKind::CrossNewShake
            | FixtureKind::CrossNewTransition
            | FixtureKind::CrossWindow
            | FixtureKind::CrossWindowNoYield
    );
    let cross_old = matches!(
        timer,
        FixtureKind::CrossOldShake
            | FixtureKind::CrossStopShake
            | FixtureKind::CrossOldTransition
            | FixtureKind::CrossOldShakeTimer
    );
    let pna_wait = cross
        || matches!(
            timer,
            FixtureKind::PnaDuringText
                | FixtureKind::PnaBeforeText
                | FixtureKind::PnaInputDuringText
                | FixtureKind::PnaInputBeforeText
        );
    let input_pna = cross
        || matches!(
            timer,
            FixtureKind::PnaInputDuringText | FixtureKind::PnaInputBeforeText
        );
    let before_pna = matches!(
        timer,
        FixtureKind::PnaBeforeText | FixtureKind::PnaInputBeforeText
    );
    let animation = matches!(
        timer,
        FixtureKind::AnimationDuringText
            | FixtureKind::AnimationBeforeText
            | FixtureKind::AnimationDuringTextEarly
    );
    let before_animation = matches!(
        timer,
        FixtureKind::AnimationBeforeText | FixtureKind::AnimationBeforeTextEarly
    );
    let timers = matches!(
        timer,
        FixtureKind::BeforeText
            | FixtureKind::DuringText
            | FixtureKind::CrossOldShakeTimer
            | FixtureKind::CallbackCreatesParallelTimer
            | FixtureKind::CallbackCreatesParallelText
    );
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
    let scene_patch_end = if scene_async {
        let mut decoder =
            advhd_script::Decoder::new(&body, advhd_script::Profile::AdvHd19910Candidate);
        std::iter::from_fn(|| decoder.next_instruction().unwrap())
            .find(|i| {
                i.pc >= 10269
                    + if recapture {
                        300
                    } else if mixed.is_some() {
                        180
                    } else {
                        80
                    }
            })
            .unwrap()
            .pc
    } else {
        0
    };
    // This assertion belongs to the licensed unmodified sample, before any
    // fixture additions. Constructed programs may legitimately add 47/48.
    let mut original_decoder =
        advhd_script::Decoder::new(&body, advhd_script::Profile::AdvHd19910Candidate);
    let mut original_animation_counts = [0usize; 2];
    while let Some(i) = original_decoder.next_instruction().unwrap() {
        match i.opcode {
            0x14 => break,
            0x47 => original_animation_counts[0] += 1,
            0x48 => original_animation_counts[1] += 1,
            _ => {}
        }
    }
    assert_eq!(original_animation_counts, [9, 4]);
    assert_eq!(body[0x27b], 0x52);
    if before_pna || before_animation {
        let original_load =
            advhd_script::native_graphics::GraphicsLoadParameters::parse(&body[0x21e..0x23e])
                .unwrap();
        assert_eq!(original_load.layer_name, b"@ANIMATION_SETKEY");
        assert_eq!(original_load.resource_name, b"ANA039A.PNA");
        assert_eq!(
            (original_load.option_flag, original_load.option_value),
            (true, 1)
        );
    }
    body[0x27b..0x29c].fill(0);
    body[0x27b] = 0x06;
    body[0x27c..0x280].copy_from_slice(&0x4e8u32.to_le_bytes());
    let mut playback = Vec::new();
    if timer == FixtureKind::Movie {
        // Original verified load options and natural-completion wait mode 1.
        playback.extend(b"\x35movie\0OP.cmv\0\x01\x01\x01");
        playback.extend(b"\x3amovie\0\x00\x01");
        assert_eq!(playback.len(), 26);
        assert_eq!(
            MovieLoadParameters::parse(&playback[1..17]).unwrap(),
            MovieLoadParameters {
                layer: b"movie",
                resource: b"OP.cmv",
                enabled: 1,
                draw_option: 1,
                audio: 1,
            }
        );
        assert_eq!(
            MovieStartParameters::parse(&playback[18..26]).unwrap(),
            MovieStartParameters {
                layer: b"movie",
                position_mode: 0,
                wait_mode: 1,
            }
        );
    }
    if timer == FixtureKind::CrossStopShakeText {
        let mut shake = cross_shake(6.0);
        shake[3..5].copy_from_slice(&2i16.to_le_bytes());
        *shake.last_mut().unwrap() = 0;
        playback.extend(shake);
    }
    playback.extend(b"\x52st02\0st02_ANIME\0");
    playback.extend(2.0f32.to_le_bytes());
    playback.extend(0i16.to_le_bytes());
    playback.extend(0.0f32.to_le_bytes());
    playback.push(2);
    playback.extend(if autoremove {
        &b"AUTOREMOVE\0\x19\x06"[..]
    } else if timers || before_pna || before_animation || cross_old {
        &b"CALLBACK_TEST\0\x19"[..]
    } else {
        &b"CALLBACK_TEST\0\x19\x06"[..]
    });
    if timers || before_pna || before_animation || cross_old {
        if matches!(
            timer,
            FixtureKind::CrossOldShake
                | FixtureKind::CrossOldShakeTimer
                | FixtureKind::CrossStopShake
        ) {
            let mut shake = cross_shake(6.0);
            if timer == FixtureKind::CrossStopShake {
                shake[3..5].copy_from_slice(&2i16.to_le_bytes());
            }
            playback.extend(shake);
        }
        if timer == FixtureKind::CrossOldTransition {
            playback.extend(cross_transition(6.0));
        }
        if before_pna {
            playback.extend(pna_play_on(
                b"st03",
                b"st03_OLD",
                if input_pna { 6.0 } else { 3.0 },
            ));
        }
        if before_animation {
            playback.extend(animation_wait(b"st03", b"OLD", 2));
        }
        if timer == FixtureKind::BeforeText
            || matches!(
                timer,
                FixtureKind::CallbackCreatesParallelTimer
                    | FixtureKind::CallbackCreatesParallelText
            )
        {
            playback.extend(timer_create(
                b"old",
                if timer == FixtureKind::BeforeText {
                    3.0
                } else {
                    8.0
                },
            ));
            playback.extend(timer_wait(b"old"));
        }
        playback.push(0x06);
    }
    playback.extend(0x8acu32.to_le_bytes());
    if timer == FixtureKind::Movie {
        assert_eq!(playback.len(), 74); // 22 bytes remain in the 96-byte patch window.
    }
    if animation || timer == FixtureKind::AnimationBeforeTextEarly {
        let root = PnaPlayParameters::parse(&playback[1..42]).unwrap();
        assert_eq!(
            (
                root.layer,
                root.animation,
                root.duration,
                root.repeats,
                root.delay,
                root.mode,
                root.callback
            ),
            (
                b"st02".as_slice(),
                b"st02_ANIME".as_slice(),
                2.0,
                0,
                0.0,
                2,
                b"CALLBACK_TEST".as_slice()
            )
        );
        if before_animation {
            assert_eq!(&playback[43..58], animation_wait(b"st03", b"OLD", 2));
        }
    }
    if matches!(
        timer,
        FixtureKind::ParallelCallbackImmediate
            | FixtureKind::ParallelCallbackTimer
            | FixtureKind::ParallelPhaseTimer
    ) {
        let mut child = playback[..playback.len() - 6].to_vec();
        // Remove root marker and jump; the PNA's callback is registered in context 1.
        assert_eq!(child.last(), Some(&0));
        child.extend(timer_create(
            b"ec",
            if timer == FixtureKind::ParallelPhaseTimer {
                8.0
            } else {
                4.0
            },
        ));
        child.extend(timer_wait(b"ec"));
        let split = 0x4e8 + 9 + child.len();
        // Executable proof, not a host-side claim that a ready callback ran.
        // Probe initializes temporary flags below 1000 to false. The callback
        // must set flag950 or this original 01 branch reaches an explicit trap.
        child.extend([0x01, 2]);
        child.extend(950u16.to_le_bytes());
        child.extend(1.0f32.to_le_bytes());
        child.extend(0x547u32.to_le_bytes());
        child.extend(0u32.to_le_bytes());
        child.extend([0x64, 0]);
        child.push(0x06);
        child.extend(0x8acu32.to_le_bytes());
        playback = vec![0xe6];
        playback.extend((split as u32).to_le_bytes());
        playback.extend(0x8acu32.to_le_bytes());
        playback.extend(child);
        assert!(playback.len() < 0x547 - 0x4e8);
        println!("round109 {timer:?} E6 pc={} child={} split={split} proof_flag=950 false_target={} end={} tail_capture={}",0x4e8,0x4e8+9,0x547,0x8ac,split+16);
    }
    if scene_async {
        playback = cross_transition(mixed.map_or(6.0, |(_, transition, _)| transition));
        playback[3..5].copy_from_slice(&36i16.to_le_bytes());
        let mut position = b"\x46st03\0\x00\x00\x00".to_vec();
        for value in [80.0f32, 0.0, 0.0, 0.0] {
            position.extend(value.to_le_bytes());
        }
        playback.splice(2..2, position);
        let mode = playback.len() - 2;
        playback[mode] = 0;
        if fixture_kind == FixtureKind::StagedShakeOnlyInner {
            playback.truncate(2 + 25); // Actual capture + decoded st03 property; omit 65 entirely.
        }
        if let Some((seconds, _, inner)) = mixed {
            let mut shake = cross_shake(seconds);
            *shake.last_mut().unwrap() = 0;
            let parameters =
                advhd_script::native_shake::ShakeParameters::parse(&shake[1..]).unwrap();
            assert_eq!(parameters.wait_mode, 0);
            // Capture precedes quake start: source has no active-shake history.
            if active_capture {
                playback.splice(0..0, shake);
            } else {
                playback.splice(2..2, shake);
            }
            if inner {
                playback.extend(position_animation(b"st03", b"MIXED", 160.0, 8.0));
                playback.extend(animation_wait(b"st03", b"MIXED", 2));
            }
        }
        if unverified_recapture {
            playback.extend([0x64, 0]);
        }
        if recapture {
            playback.extend(timer_create(b"recap", 1.2));
            playback.extend(timer_wait(b"recap"));
            playback.extend([0x64, 0]);
            let mut position = b"\x46st03\0\x00\x00\x00".to_vec();
            for value in [160.0f32, 0.0, 0.0, 0.0] {
                position.extend(value.to_le_bytes());
            }
            playback.extend(position);
            // Occupied 65 must retain the original six-second clock, not start this two-second one.
            let mut attempted = cross_transition(2.0)[2..].to_vec();
            attempted[1..3].copy_from_slice(&36i16.to_le_bytes());
            let mode = attempted.len() - 2;
            attempted[mode] = 0;
            playback.extend(&attempted);
            if fixture_kind == FixtureKind::StagedRecaptureTwice {
                playback.extend(timer_create(b"recap2", 0.8));
                playback.extend(timer_wait(b"recap2"));
                playback.extend([0x64, 0]);
                playback.extend(&attempted);
            }
            if fixture_kind == FixtureKind::StagedRecaptureInner {
                playback.extend(position_animation(b"st03", b"RECAP", 160.0, 8.0));
                playback.extend(animation_wait(b"st03", b"RECAP", 2));
            }
        }
        if preload_capture {
            let mut prelude = timer_create(b"pre", 0.016);
            prelude.extend(timer_wait(b"pre"));
            playback.splice(0..0, prelude);
        }
        playback.push(0x06);
        playback.extend(0x8acu32.to_le_bytes());
        let scene_pc = 10269;
        body[scene_pc..scene_patch_end].fill(0);
        body[scene_pc..scene_pc + playback.len()].copy_from_slice(&playback);
        playback = vec![0x06];
        playback.extend((scene_pc as u32).to_le_bytes());
        if mixed.is_some() {
            println!("round113 mixed={mixed:?} active_capture={active_capture} preload_timer={preload_capture}; effect36 mode0, direct operands, no callback registration");
        } else {
            println!("round112 independent async capture10269 position10271 effect10296 rootT2278 duration6s effect36 mode0 no_callback_registration");
        }
    }
    assert!(playback.len() <= 0x548 - 0x4e8);
    body[0x4e8..0x548].fill(0);
    body[0x4e8..0x4e8 + playback.len()].copy_from_slice(&playback);
    if matches!(
        timer,
        FixtureKind::ParallelCallbackImmediate
            | FixtureKind::ParallelCallbackTimer
            | FixtureKind::ParallelPhaseTimer
    ) {
        body[0x547] = 0xff;
    }
    for (out, value) in bytes[offset..offset + body.len()].iter_mut().zip(body) {
        *out = value.rotate_left(2);
    }

    let mut callback = Vec::new();
    if matches!(
        timer,
        FixtureKind::ParallelCallbackImmediate
            | FixtureKind::ParallelCallbackTimer
            | FixtureKind::ParallelPhaseTimer
    ) {
        callback.push(0x0b);
        callback.extend(950u16.to_le_bytes());
        callback.push(1);
    }
    if matches!(
        timer,
        FixtureKind::CrossStopShake | FixtureKind::CrossStopShakeText
    ) {
        callback.extend([0x68, 0]);
    }

    if timer == FixtureKind::CrossNewShake {
        callback.extend(cross_shake(6.0));
    }
    if timer == FixtureKind::CrossNewTransition {
        let mut effect = cross_transition(6.0);
        let mut position = b"\x46st02\0\x00\x00\x00".to_vec();
        for value in [80.0f32, 0.0, 0.0, 0.0] {
            position.extend(value.to_le_bytes());
        }
        effect.splice(2..2, position);
        callback.extend(effect);
    }
    if matches!(
        timer,
        FixtureKind::CrossWindow | FixtureKind::CrossWindowNoYield
    ) {
        callback.extend([0x16, 0, u8::from(timer == FixtureKind::CrossWindowNoYield)]);
    }
    if timers {
        callback.extend(timer_create(b"new", 2.0));
        callback.extend(timer_wait(b"new"));
    }
    if pna_wait {
        let mut play = pna_play(
            b"st02_ANIME",
            if cross {
                6.0
            } else if input_pna {
                12.0
            } else {
                2.0
            },
        );
        if input_pna {
            let mode_offset = play.len() - 2;
            play[mode_offset] = 2;
            let parameters = PnaPlayParameters::parse(&play[1..]).unwrap();
            assert_eq!(
                (
                    parameters.duration,
                    parameters.repeats,
                    parameters.delay,
                    parameters.mode,
                    parameters.callback
                ),
                (if cross { 6.0 } else { 12.0 }, 0, 0.0, 2, b"".as_slice())
            );
        }
        callback.extend(play);
    }
    if animation {
        callback.extend(position_animation(b"st02", b"NEW", 80.0, 2.0));
        callback.extend(animation_wait(b"st02", b"NEW", 2));
    }
    if matches!(
        timer,
        FixtureKind::ParallelCallbackTimer | FixtureKind::ParallelPhaseTimer
    ) {
        callback.extend(timer_create(
            b"nested",
            if timer == FixtureKind::ParallelPhaseTimer {
                3.0
            } else {
                0.3
            },
        ));
        callback.extend(timer_wait(b"nested"));
    }
    let parallel_callback = matches!(
        timer,
        FixtureKind::ParallelCallbackImmediate
            | FixtureKind::ParallelCallbackTimer
            | FixtureKind::ParallelPhaseTimer
    );
    let inside_callback = matches!(
        timer,
        FixtureKind::CallbackCreatesParallelTimer | FixtureKind::CallbackCreatesParallelText
    );
    if inside_callback {
        callback = vec![0xe6; 9];
        callback.extend(timer_create(b"prefix", 0.3));
        callback.extend(timer_wait(b"prefix"));
        callback.extend([0x0b, 0xb6, 3, 1]); // temporary flag950
        let split = callback.len();
        callback.extend(timer_create(b"tail", 0.4));
        callback.extend(timer_wait(b"tail"));
        callback.extend([0x01, 2]);
        callback.extend(950u16.to_le_bytes());
        callback.extend(1.0f32.to_le_bytes());
        let trap_patch = callback.len();
        callback.extend([0; 8]);
        let capture = callback.len();
        callback.extend([0x64, 0]);
        callback.extend([0x0b, 0xb7, 3, 1]); // flag951 only after prefix gate
        let end = callback.len();
        callback[1..5].copy_from_slice(&(split as u32).to_le_bytes());
        callback[5..9].copy_from_slice(&(end as u32).to_le_bytes());
        if timer == FixtureKind::CallbackCreatesParallelTimer {
            callback.extend(timer_create(b"callbackroot", 0.6));
            callback.extend(timer_wait(b"callbackroot"));
        } else {
            callback.push(0x14);
            callback.extend(0u32.to_le_bytes());
            callback.extend(b"char\0Callback E6 root%K%P\0\0");
        }
        callback.extend([0x01, 2]);
        callback.extend(951u16.to_le_bytes());
        callback.extend(1.0f32.to_le_bytes());
        let root_trap_patch = callback.len();
        callback.extend([0; 8]);
        callback.push(5);
        let trap = callback.len();
        callback.push(0xff);
        callback[trap_patch..trap_patch + 4].copy_from_slice(&(trap as u32).to_le_bytes());
        callback[root_trap_patch..root_trap_patch + 4]
            .copy_from_slice(&(trap as u32).to_le_bytes());
        println!("round110 {timer:?} E6@0 child9 split{split} end{end} capture{capture} trap{trap} prefix0.3 tail0.4 root0.6/14 oldroot8 flags950/951 bytes={callback:02x?}");
    }
    if !parallel_callback && !inside_callback {
        callback.push(0x14);
        callback.extend(0u32.to_le_bytes());
        callback.extend(b"char\0Callback%K%P\0\0");
    }
    let callback_wait_pc = callback.len();
    if !inside_callback {
        callback.push(0x05);
    }
    if parallel_callback {
        println!("round109 {timer:?} callback_flag_write_pc=0 callback_return_pc={callback_wait_pc} callback_bytes={callback:02x?}");
    }
    let mut callback_payload: Vec<_> = callback.iter().map(|b| b.rotate_left(2)).collect();
    callback_payload.extend([0; 8]); // Constructed envelope, not an inferred commercial footer.
    let original_calls = fs::read(&files.calls).unwrap();
    let calls = WillV2Archive::parse(&original_calls).unwrap();
    let mut entries: Vec<_> = calls
        .entries()
        .iter()
        .map(|e| (e.name().to_owned(), e.raw_payload().to_vec()))
        .collect();
    if before_pna || before_animation || scene_static {
        let entry = entries
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case("ANA039A.ws2"))
            .unwrap();
        let original: Vec<_> = Footer8Envelope::split_raw(&entry.1)
            .unwrap()
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder =
            advhd_script::Decoder::new(&original, advhd_script::Profile::AdvHd19910Candidate);
        let mut extra = b"\x34st03\0ANA039A.PNA\0\x01\x01".to_vec();
        let mut keys = Vec::new();
        while let Some(i) = decoder.next_instruction().unwrap() {
            if i.opcode != 0x51 {
                continue;
            }
            let key = PnaKeyParameters::parse(i.operands).unwrap();
            assert_eq!(key.layer, b"@ANIMATION_SETKEY");
            assert_eq!(key.animation, b"@ANIMATION_KEY");
            keys.push((key.frame, key.fraction, key.flag));
            extra.extend(b"\x51st03\0st03_OLD\0");
            extra.extend(key.frame.to_le_bytes());
            extra.extend(key.fraction.to_le_bytes());
            extra.push(u8::from(key.flag));
        }
        assert_eq!(
            keys,
            [
                (0, 0.0, false),
                (1, 0.25, false),
                (2, 0.5, false),
                (3, 0.75, false)
            ]
        );
        assert_eq!(&original[0xb1..], &[5, 0xff]);
        let mut patched = original[..0xb1].to_vec();
        if before_animation || scene_static {
            // Select a real, retained ANA039A frame without a PNA wait.
            // A loaded PNA has no visible frame until a track is played.
            extra = b"\x34st03\0ANA039A.PNA\0\x01\x01".to_vec();
            let load =
                advhd_script::native_graphics::GraphicsLoadParameters::parse(&extra[1..]).unwrap();
            assert_eq!(
                (
                    load.layer_name,
                    load.resource_name,
                    load.option_flag,
                    load.option_value
                ),
                (b"st03".as_slice(), b"ANA039A.PNA".as_slice(), true, 1)
            );
            let mut still = b"\x51st03\0STILL\0".to_vec();
            still.extend(3i16.to_le_bytes());
            still.extend(0.0f32.to_le_bytes());
            still.push(0);
            assert_eq!(
                PnaKeyParameters::parse(&still[1..]).unwrap(),
                PnaKeyParameters {
                    layer: b"st03",
                    animation: b"STILL",
                    frame: 3,
                    fraction: 0.0,
                    flag: false,
                }
            );
            extra.extend(still);
            let mut select = b"\x52st03\0STILL\0".to_vec();
            select.extend(0.0f32.to_le_bytes());
            select.extend(0i16.to_le_bytes());
            select.extend(0.0f32.to_le_bytes());
            select.extend([0, 0]);
            assert_eq!(
                PnaPlayParameters::parse(&select[1..]).unwrap(),
                PnaPlayParameters {
                    layer: b"st03",
                    animation: b"STILL",
                    duration: 0.0,
                    repeats: 0,
                    delay: 0.0,
                    mode: 0,
                    callback: b"",
                }
            );
            extra.extend(select);
            if !scene_static {
                extra.extend(position_animation(
                    b"st03",
                    b"OLD",
                    40.0,
                    if timer == FixtureKind::AnimationBeforeTextEarly {
                        8.0
                    } else {
                        3.0
                    },
                ));
            }
        }
        if timer == FixtureKind::PnaInputBeforeText {
            // The old full-canvas opaque PNA must expose the new PNA to visual QA.
            // 46 SET position, direct values; never change the earlier round94 fixture.
            let mut position = b"\x46st03\0\x00\x00\x00".to_vec();
            for value in [640.0f32, 0.0, 0.0, 0.0] {
                position.extend(value.to_le_bytes());
            }
            let mut decoded =
                advhd_script::Decoder::new(&position, advhd_script::Profile::AdvHd19910Candidate);
            let instruction = decoded.next_instruction().unwrap().unwrap();
            assert_eq!(instruction.opcode, 0x46);
            assert_eq!(&instruction.operands[..8], b"st03\0\x00\x00\x00");
            assert_eq!(
                f32::from_le_bytes(instruction.operands[8..12].try_into().unwrap()),
                640.0
            );
            extra.extend(position);
        }
        patched.extend(extra);
        patched.extend([5, 0xff]);
        let mut encoded: Vec<_> = patched.iter().map(|b| b.rotate_left(2)).collect();
        encoded.extend([0; 8]);
        entry.1 = encoded;
    }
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
        "advhd-callback-{}-{autoremove}-{fixture_kind:?}-{}",
        std::process::id(),
        NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("AdvHD.cmv"), &bytes).unwrap();
    fs::write(dir.join("Rio.arc"), &repacked).unwrap();
    if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let output = PathBuf::from(output);
        // Early-input exports have their own namespace. Exporting round96 must
        // never replace the earlier nine fixtures used by prior evidence.
        let early_export = match timer {
            FixtureKind::ParallelCallbackImmediate => Some("round109-e6-immediate"),
            FixtureKind::ParallelCallbackTimer => Some("round109-e6-timer"),
            FixtureKind::ParallelPhaseTimer => Some("round111-e6-phase-timer"),
            FixtureKind::CallbackCreatesParallelTimer => Some("round110-callback-e6-timer"),
            FixtureKind::CallbackCreatesParallelText => Some("round110-callback-e6-text"),
            FixtureKind::CrossOldShake => Some("round107-old-shake"),
            FixtureKind::CrossStopShake => Some("round108-old-shake-stop"),
            FixtureKind::CrossStopShakeText => Some("round108-shake-stop-text"),
            FixtureKind::CrossOldShakeTimer => Some("round107-old-shake-timer"),
            FixtureKind::CrossOldTransition => Some("round107-old-transition"),
            FixtureKind::CrossNewShake => Some("round107-new-shake"),
            FixtureKind::CrossNewTransition => Some("round107-new-transition"),
            FixtureKind::CrossWindow => Some("round107-window"),
            FixtureKind::CrossWindowNoYield => Some("round107-window-no-yield"),
            FixtureKind::PnaInputDuringText => Some("round106-text-pna-input"),
            FixtureKind::PnaInputBeforeText => Some("round106-pna-input"),
            FixtureKind::AnimationBeforeTextEarly => Some("round96-animation-early"),
            FixtureKind::AnimationDuringTextEarly => Some("round96-text-animation-early"),
            _ => None,
        };
        if let Some(prefix) = early_export {
            fs::write(output.join(format!("{prefix}-opening.arc")), &bytes).unwrap();
            fs::write(output.join(format!("{prefix}-calls.arc")), &repacked).unwrap();
        } else {
            fs::write(
                output.join(if autoremove {
                    "round92-autoremove-opening.arc"
                } else if timer == FixtureKind::AnimationDuringText {
                    "round95-text-animation-opening.arc"
                } else if before_animation {
                    "round95-animation-waits-opening.arc"
                } else if timer == FixtureKind::PnaDuringText {
                    "round94-text-pna-opening.arc"
                } else if before_pna {
                    "round94-pna-waits-opening.arc"
                } else if timer == FixtureKind::Movie {
                    "round94-movie-opening.arc"
                } else if timer == FixtureKind::DuringText {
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
                } else if timer == FixtureKind::AnimationDuringText {
                    "round95-text-animation-calls.arc"
                } else if before_animation {
                    "round95-animation-waits-calls.arc"
                } else if timer == FixtureKind::PnaDuringText {
                    "round94-text-pna-calls.arc"
                } else if before_pna {
                    "round94-pna-waits-calls.arc"
                } else if timer == FixtureKind::Movie {
                    "round94-movie-calls.arc"
                } else if timer == FixtureKind::DuringText {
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
    }
    files.opening = dir.join("AdvHD.cmv");
    files.calls = dir.join("Rio.arc");
    (files, Fixture(dir), callback_wait_pc)
}

#[test]
#[ignore = "constructed callback script using licensed original archives"]
fn pna_callback_text_consumes_two_waits_then_returns_to_original_story() {
    run_text_callback_fixture(FixtureKind::None);
}

#[test]
#[ignore = "constructed movie/callback script using licensed original archives; synthetic host final frame"]
fn movie_eof_host_frame_precedes_pna_callback_and_two_text_inputs() {
    run_text_callback_fixture(FixtureKind::Movie);
}

fn run_text_callback_fixture(kind: FixtureKind) {
    let (files, _fixture, callback_pc) = fixture_variant(false, kind);
    assert_eq!(callback_pc, 24);
    let stage = Cell::new(0);
    let inputs = Cell::new(0);
    let ticks = Cell::new(0);
    let rearmed = RefCell::new(None);
    let checkpoint_allowed = Cell::new(true);
    let autosave_seen = Cell::new(false);
    let movie_stage = Cell::new(0);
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
                        movie_stage.get(),
                        if kind == FixtureKind::Movie { 2 } else { 0 }
                    );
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
                SceneUpdate::MoviePrepare { resource } => {
                    assert_eq!(kind, FixtureKind::Movie);
                    assert_eq!(resource, "OP.cmv");
                    assert_eq!(movie_stage.replace(1), 0);
                }
                SceneUpdate::MoviePlay { pc, mode, last } => {
                    assert_eq!(kind, FixtureKind::Movie);
                    assert_eq!((pc, mode), (0x4f9, 1));
                    assert_eq!(movie_stage.replace(2), 1);
                    // CPU test only: this host supplies a synthetic frame and
                    // does not decode or claim verification of original media.
                    *last = Some(Frame {
                        width: 1280,
                        height: 720,
                        argb: vec![0xff123456u32 as i32; 1280 * 720],
                    });
                }
                SceneUpdate::PollParallelText { id, advance, .. } => {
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
    if kind == FixtureKind::Movie {
        assert_eq!(movie_stage.get(), 2);
        println!("Movie fixture uses 26 bytes before PNA: prepare OP.cmv at0x4e8, play mode1 at0x4f9; CPU host supplied a synthetic final frame, not decoded video. Android natural EOF and persistent F1 cold restoration require separate validation.");
    }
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
    run_before_text_waits(FixtureKind::BeforeText);
}

#[test]
#[ignore = "constructed multiple PNA wait callback script using licensed original archives"]
fn pna_callback_interrupts_old_pna_wait_and_both_tracks_complete_before_text() {
    run_before_text_waits(FixtureKind::PnaBeforeText);
}

fn run_before_text_waits(kind: FixtureKind) {
    let (files, _fixture, callback_pc) = fixture_variant(false, kind);
    assert_eq!(
        callback_pc,
        if matches!(
            kind,
            FixtureKind::PnaBeforeText | FixtureKind::PnaDuringText
        ) {
            53
        } else {
            41
        }
    );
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
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 320, "timed callback did not reach text");
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("timed fixture has only one text registration")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 2);
    assert_eq!(inputs.get(), 1);
    println!("{kind:?} PNA callback: old3s wait interrupted by PNA2s callback, callback new2s wait yielded; first text CALLBACK_TEST PC{callback_pc} at tick{}, one click returned to original CO_01 PC2278.", callback_tick.get());
}

#[test]
#[ignore = "constructed text/timer callback script using licensed original archives"]
fn pna_callback_timer_preserves_old_text_wait_until_input_before_new_text() {
    run_old_text_new_wait(FixtureKind::DuringText);
}

#[test]
#[ignore = "constructed text/PNA callback script using licensed original archives"]
fn pna_callback_pna_wait_preserves_old_text_before_new_text() {
    run_old_text_new_wait(FixtureKind::PnaDuringText);
}

fn run_old_text_new_wait(kind: FixtureKind) {
    let (files, _fixture, callback_pc) = fixture_variant(false, kind);
    assert_eq!(
        callback_pc,
        if matches!(
            kind,
            FixtureKind::PnaBeforeText | FixtureKind::PnaDuringText
        ) {
            53
        } else {
            41
        }
    );
    let stage = Cell::new(0);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0usize);
    let waited_after_wait = Cell::new(false);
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
                    assert!(waited_after_wait.get());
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
                        "callback stalled after timed wait completion"
                    );
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = stage.get() == 2 || (stage.get() == 1 && ticks.get() == 250);
                    if stage.get() == 1 && ticks.get() == 250 {
                        assert_eq!(inputs.get(), 0);
                        waited_after_wait.set(true);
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
    println!("{kind:?} text callback: held original CO_01 PC2278 for250 ticks, PNA callback entered at125 and new2s wait yielded; old text still blocked after wait, first click enabled CALLBACK_TEST PC{callback_pc}, second click returned to CO_01 PC2323.");
}

#[test]
#[ignore = "constructed text/property-animation callback script using licensed original archives"]
fn pna_callback_property_animation_preserves_old_text_before_new_text() {
    run_animation_callback(FixtureKind::AnimationDuringText);
}

#[test]
#[ignore = "constructed property-animation callback script using licensed original archives"]
fn pna_callback_interrupts_old_property_animation_and_new_animation_yields() {
    run_animation_callback(FixtureKind::AnimationBeforeText);
}

#[test]
#[ignore = "constructed early-input text/property-animation callback using licensed original archives"]
fn pna_callback_early_input_consumes_old_text_and_new_animation_finishes_naturally() {
    let (files, _fixture, callback_pc) =
        fixture_variant(false, FixtureKind::AnimationDuringTextEarly);
    assert_eq!(callback_pc, 79);
    let stage = Cell::new(0);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0usize);
    let moving_frame = RefCell::new(None::<Frame>);
    let final_frame = RefCell::new(None::<Frame>);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, render| {
            let script = String::from_utf16(&text.script).unwrap();
            match stage.get() {
                0 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    stage.set(1);
                }
                1 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_TEST", 79));
                    assert_eq!((ticks.get(), inputs.get()), (250, 1));
                    assert_eq!(String::from_utf16(&text.markup.text).unwrap(), "Callback");
                    let frame = render();
                    assert_eq!((frame.width, frame.height), (1280, 720));
                    let black = 0xff000000u32 as i32;
                    assert!(frame
                        .argb
                        .chunks(1280)
                        .all(|row| row[..80].iter().all(|&p| p == black)));
                    assert!(frame.argb.iter().any(|&p| p != black));
                    assert!(frame.argb != moving_frame.borrow().as_ref().unwrap().argb);
                    *final_frame.borrow_mut() = Some(frame);
                    stage.set(2);
                }
                2 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2323));
                    assert_eq!((ticks.get(), inputs.get()), (250, 2));
                    assert!(render().argb == final_frame.borrow().as_ref().unwrap().argb);
                    stage.set(3);
                    return false;
                }
                _ => panic!("unexpected text after early-input callback"),
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() <= 250);
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = (stage.get() == 1 && ticks.get() == 150) || stage.get() == 2;
                    if *advance {
                        inputs.set(inputs.get() + 1);
                    }
                }
                SceneUpdate::Motion { render, .. } | SceneUpdate::IdleMotion { render, .. }
                    if inputs.get() == 1
                        && (175..=200).contains(&ticks.get())
                        && moving_frame.borrow().is_none() =>
                {
                    *moving_frame.borrow_mut() = Some(render());
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("old text input must not consume the future callback text")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!((stage.get(), inputs.get()), (3, 2));
    println!("round96 old CO_01 PC2278 input at150 consumes only old text; callback NEW animation continues through tick250 to real +80 pixels, CALLBACK_TEST PC79 then needs its own input to return CO_01 PC2323.");
}

#[test]
#[ignore = "constructed early-input property-animation/text callback using licensed original archives"]
fn pna_callback_early_input_interrupts_old_animation_and_consumes_callback_text() {
    let (files, _fixture, callback_pc) =
        fixture_variant(false, FixtureKind::AnimationBeforeTextEarly);
    assert_eq!(callback_pc, 24);
    let stage = Cell::new(0);
    let pure_input_visible = Cell::new(false);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0usize);
    let moving_frame = RefCell::new(None::<Frame>);
    let interrupted_final = RefCell::new(None::<Frame>);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, render| {
            let script = String::from_utf16(&text.script).unwrap();
            match stage.get() {
                0 => {
                    assert!(
                        !pure_input_visible.get(),
                        "animation end must precede the new text snapshot"
                    );
                    assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_TEST", 24));
                    assert_eq!((ticks.get(), inputs.get()), (125, 0));
                    assert_eq!(String::from_utf16(&text.markup.text).unwrap(), "Callback");
                    stage.set(1);
                    can_continue
                }
                1 => {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    assert_eq!((ticks.get(), inputs.get()), (151, 1));
                    let frame = render();
                    assert_eq!((frame.width, frame.height), (1280, 720));
                    assert!(frame.argb.iter().any(|&p| p != 0xff000000u32 as i32));
                    assert!(frame.argb != moving_frame.borrow().as_ref().unwrap().argb);
                    *interrupted_final.borrow_mut() = Some(frame);
                    stage.set(2);
                    false
                }
                _ => panic!("unexpected text after early old-animation input"),
            }
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait { .. } => pure_input_visible.set(true),
                SceneUpdate::AnimationWaitEnd { .. } => pure_input_visible.set(false),
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() <= 151, "interrupted old animation did not finish on its next tick");
                    if ticks.get() == 151 {
                        assert_eq!((stage.get(), inputs.get()), (1, 1));
                    }
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = stage.get() == 1 && ticks.get() == 150;
                    if *advance {
                        assert_eq!(inputs.replace(1), 0);
                    }
                }
                SceneUpdate::Motion { render, .. } | SceneUpdate::IdleMotion { render, .. }
                    if (145..=150).contains(&ticks.get()) =>
                {
                    *moving_frame.borrow_mut() = Some(render());
                }
                SceneUpdate::TextWaitRemaining { .. } => panic!("the interrupt's empty type0 cascades into the callback text; no text token remains"),
                _ => {}
            }
            true
        }
    ));
    assert_eq!((stage.get(), inputs.get()), (2, 1));
    // Rendering the same fixture through its natural 8s completion provides a
    // pixel oracle despite st02 at x=0 overlapping the shifted st03 layer.
    let natural_stage = Cell::new(0);
    let natural_ticks = Cell::new(0usize);
    let natural_inputs = Cell::new(0usize);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, render| {
            let script = String::from_utf16(&text.script).unwrap();
            if natural_stage.get() == 0 {
                assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_TEST", 24));
                assert_eq!(natural_ticks.get(), 125);
                natural_stage.set(1);
                can_continue
            } else {
                assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                assert_eq!((natural_ticks.get(), natural_inputs.get()), (500, 1));
                assert!(
                    render().argb == interrupted_final.borrow().as_ref().unwrap().argb,
                    "interrupt next-tick endpoint must exactly match natural OLD +40 completion"
                );
                natural_stage.set(2);
                false
            }
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    natural_ticks.set(natural_ticks.get() + 1);
                    assert!(natural_ticks.get() <= 500);
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = natural_ticks.get() == 500;
                    if *advance {
                        assert_eq!(natural_inputs.replace(1), 0);
                    }
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("natural fixture has only one text registration")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!((natural_stage.get(), natural_inputs.get()), (2, 1));
    println!("round96 OLD47 st03 +40/8s, OLD48 mode2 PC0x513; root PNA2s callback directly submits text PC24 at125. One click at150 interrupts OLD and consumes callback text in the same input loop; no rearm, no immediate return. Next tick151 completes OLD, changes real ANA039A CPU pixels and returns CO_01 PC2278.");
}

fn run_animation_callback(kind: FixtureKind) {
    let before = kind == FixtureKind::AnimationBeforeText;
    let (files, _fixture, callback_pc) = fixture_variant(false, kind);
    // NEW 47 occupies 40 bytes, NEW 48 occupies 15, text occupies 24.
    assert_eq!(callback_pc, 79);
    let stage = Cell::new(0);
    let ticks = Cell::new(0usize);
    let inputs = Cell::new(0usize);
    let final_frame = RefCell::new(None::<Frame>);
    let moving_frame = RefCell::new(None::<Frame>);
    let saw_old_motion = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, render| {
            let script = String::from_utf16(&text.script).unwrap();
            if !before && stage.get() == 0 {
                assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                stage.set(1);
            } else if (before && stage.get() == 0) || (!before && stage.get() == 1) {
                assert_eq!(
                    (script.as_str(), wait.next_pc),
                    ("CALLBACK_TEST", callback_pc)
                );
                assert_eq!(String::from_utf16(&text.markup.text).unwrap(), "Callback");
                assert_eq!(
                    ticks.get(),
                    250,
                    "serialized old/new waits would arrive at tick313"
                );
                assert_eq!(inputs.get(), usize::from(!before));
                let frame = render();
                assert_eq!((frame.width, frame.height), (1280, 720));
                let black = 0xff000000u32 as i32;
                let offset = if before { 40 } else { 80 };
                assert!(
                    frame
                        .argb
                        .chunks(1280)
                        .all(|row| row[..offset].iter().all(|&p| p == black)),
                    "completed position tracks must shift every visible source past x={offset}"
                );
                assert!(
                    frame.argb.iter().any(|&p| p != black),
                    "real ANA039A pixels must remain visible"
                );
                if before {
                    assert!(
                        frame
                            .argb
                            .chunks(1280)
                            .any(|row| row[40..80].iter().any(|&p| p != black)),
                        "old st03 must complete at +40, visibly ahead of new st02 at +80"
                    );
                }
                let motion = moving_frame.borrow();
                let motion = motion
                    .as_ref()
                    .expect("property wait must present intermediate CPU motion");
                assert!(
                    motion.argb != frame.argb,
                    "animation must change rendered pixels"
                );
                *final_frame.borrow_mut() = Some(frame);
                stage.set(2);
            } else {
                assert_eq!(stage.get(), 2);
                assert_eq!(inputs.get(), if before { 1 } else { 2 });
                assert_eq!(
                    (script.as_str(), wait.next_pc),
                    ("CO_01", if before { 2278 } else { 2323 })
                );
                assert!(
                    render().argb == final_frame.borrow().as_ref().unwrap().argb,
                    "completed old/new tracks must remain at their final CPU-rendered position"
                );
                stage.set(3);
                return false;
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() <= 250, "callback wait serialized or stalled");
                }
                SceneUpdate::Motion { render, .. } | SceneUpdate::IdleMotion { render, .. } => {
                    if (150..=200).contains(&ticks.get()) && moving_frame.borrow().is_none() {
                        *moving_frame.borrow_mut() = Some(render());
                    }
                    if before && ticks.get() > 0 && ticks.get() < 125 {
                        saw_old_motion.set(true);
                    }
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance =
                        stage.get() == 2 || (!before && stage.get() == 1 && ticks.get() == 250);
                    if *advance {
                        inputs.set(inputs.get() + 1);
                    }
                }
                SceneUpdate::TextWaitRemaining { .. } => {
                    panic!("old text must finish before callback text is submitted")
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(stage.get(), 3);
    assert_eq!(inputs.get(), if before { 1 } else { 2 });
    if before {
        assert!(saw_old_motion.get());
        println!("AnimationBeforeText retained image: st03 load ANA039A.PNA option=true/1; STILL key frame3 fraction0 flag0, play duration0 repeat0 delay0 mode0 callback empty; ANA039A PC0xb1 load, 0xc5 key, 0xd8 play, 0xf0 OLD47, 0x118 return; CO_01 PC0x513 OLD48 mode2. Callback PC0 NEW47, PC40 NEW48, PC55 text, PC79 return.");
    }
    println!("{kind:?}: constructed licensed ANA039A fixture, root PNA2s callback, old st03/OLD position +40/3s mode2 (before-text only), new st02/NEW position +80/2s mode2; group1 curve0 mask0 values[x,0,0,0] repeat0 delay0, 48 repeat_override0 flag0 callback empty; callback text PC79 at250 ticks (serial313 rejected); real CPU pixels move and persist; not a commercial natural-story claim.");
}

#[test]
#[ignore = "constructed callback mode2 PNA scripts using licensed original archives"]
fn callback_mode_two_pna_old_text_and_old_mode_one_natural_and_early_input() {
    for kind in [
        FixtureKind::PnaInputDuringText,
        FixtureKind::PnaInputBeforeText,
    ] {
        for early in [false, true] {
            let (files, _fixture, callback_pc) = fixture_variant(false, kind);
            assert_eq!(callback_pc, 53);
            let old_text = kind == FixtureKind::PnaInputDuringText;
            let stage = Cell::new(0);
            let ticks = Cell::new(0usize);
            let text_inputs = Cell::new(0usize);
            let pna_inputs = Cell::new(0usize);
            let wait_boundaries = Cell::new(0usize);
            let wait_ends = Cell::new(0usize);
            let callback_wait_token = Cell::new(None);
            let early_frame = RefCell::new(None::<Frame>);
            let visible_motion = Cell::new(false);
            assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
                &files,
                ProbeScope {
                    delegate_audio_playback: true,
                    retain_history_checkpoints: false,
                    ..ProbeScope::through_composited_transitions()
                },
                |text, wait, can_continue, render| {
                    let script = String::from_utf16(&text.script).unwrap();
                    println!(
                        "round106 {kind:?} early={early} tick={} T {script}:{} inputs={}/{}",
                        ticks.get(),
                        wait.next_pc,
                        text_inputs.get(),
                        pna_inputs.get()
                    );
                    if old_text && stage.get() == 0 {
                        assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                        stage.set(1);
                    } else if stage.get() <= 1 {
                        assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_TEST", 53));
                        assert_eq!(text_inputs.get(), usize::from(old_text));
                        assert_eq!(pna_inputs.get(), usize::from(early));
                        assert_eq!(
                            ticks.get(),
                            if early {
                                if old_text {
                                    160
                                } else {
                                    375
                                }
                            } else if old_text {
                                900
                            } else {
                                875
                            }
                        );
                        if early {
                            *early_frame.borrow_mut() = Some(render());
                        }
                        stage.set(2);
                    } else {
                        assert_eq!(stage.get(), 2);
                        assert_eq!(
                            (script.as_str(), wait.next_pc),
                            ("CO_01", if old_text { 2323 } else { 2278 })
                        );
                        assert_eq!(text_inputs.get(), 1 + usize::from(old_text));
                        stage.set(3);
                        return false;
                    }
                    can_continue
                },
                |_| {},
                |event| {
                    match event {
                        SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                            ticks.set(ticks.get() + 1);
                            assert!(ticks.get() <= 900, "callback input wait stalled");
                        }
                        SceneUpdate::PollParallelText { advance, .. } => {
                            *advance = (stage.get() == 2 && (!early || ticks.get() >= 700))
                                || (old_text
                                    && stage.get() == 1
                                    && ticks.get() == if early { 150 } else { 900 });
                            if *advance {
                                text_inputs.set(text_inputs.get() + 1);
                            }
                        }
                        SceneUpdate::AnimationWait { script, pc, id, .. }
                            if script == "CALLBACK_TEST" =>
                        {
                            callback_wait_token.set(Some(id));
                            println!(
                                "round106 {kind:?} early={early} tick={} B {script}:{pc}",
                                ticks.get()
                            );
                            assert_eq!((script, pc), ("CALLBACK_TEST", 29));
                            wait_boundaries.set(wait_boundaries.get() + 1);
                        }
                        SceneUpdate::PollAnimationWait { advance, .. } => {
                            *advance = early
                                && ticks.get() == if old_text { 160 } else { 150 }
                                && pna_inputs.get() == 0;
                            if *advance {
                                pna_inputs.set(pna_inputs.get() + 1);
                            }
                        }
                        SceneUpdate::AnimationWaitEnd { id }
                            if callback_wait_token.get() == Some(id) =>
                        {
                            println!("round106 {kind:?} early={early} tick={} B:end", ticks.get());
                            wait_ends.set(wait_ends.get() + 1);
                        }
                        SceneUpdate::Motion { render, .. }
                        | SceneUpdate::IdleMotion { render, .. }
                            if early
                                && stage.get() == 2
                                && ticks.get() >= 650
                                && !visible_motion.get() =>
                        {
                            let current = render();
                            let initial = early_frame.borrow();
                            let initial = initial.as_ref().unwrap();
                            let changed = current
                                .argb
                                .chunks(1280)
                                .zip(initial.argb.chunks(1280))
                                .any(|(a, b)| a[..640] != b[..640]);
                            assert!(changed, "selected input PNA must keep changing visible left-half pixels after its wait registration is consumed");
                            visible_motion.set(true);
                            println!("round106 {kind:?} early=true visible-left-motion tick={} verified=true", ticks.get());
                        }
                        SceneUpdate::TextWaitRemaining { .. } => {
                            panic!("older text consumes its own gesture before new PNA")
                        }
                        _ => {}
                    }
                    true
                }
            ));
            assert_eq!(stage.get(), 3);
            assert_eq!(visible_motion.get(), early);
            assert_eq!(pna_inputs.get(), usize::from(early));
            assert_eq!(wait_boundaries.get(), usize::from(!old_text || early));
            assert_eq!(wait_ends.get(), wait_boundaries.get());
        }
    }
}

#[test]
#[ignore = "licensed original ANA039A opacity and active-clock evidence"]
fn callback_pna_wait_overlay_and_clock_evidence() {
    let files = OpeningFiles::from_env();
    let bytes = fs::read(&files.graphics).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("ANA039A.PNA"))
        .unwrap();
    let pna = advhd_image::Pna::parse(entry.raw_payload()).unwrap();
    assert_eq!(pna.canvas_size(), (1280, 720));
    for (index, record) in pna.records().iter().take(4).enumerate() {
        let image = advhd_image::decode_png_rgba8(record.payload(), Default::default()).unwrap();
        let opaque = image
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] == 255)
            .count();
        println!(
            "ANA039A frame{index} rect=({},{},{},{}) opaque={opaque}/{}",
            record.x(),
            record.y(),
            image.width(),
            image.height(),
            image.rgba().len() / 4
        );
        assert_eq!(
            (record.x(), record.y(), image.width(), image.height()),
            (0, 0, 1280, 720)
        );
        assert_eq!(opaque, 1280 * 720);
    }
    let mut bank = advhd_vm::PnaAnimationBank::default();
    let animation: Vec<_> = "st02_ANIME".encode_utf16().collect();
    for frame in 0..4 {
        bank.register(
            animation.clone(),
            advhd_vm::PnaKey {
                frame,
                fraction: f32::from(frame) * 0.25,
                flag: false,
            },
        )
        .unwrap();
    }
    bank.play_once(&animation, 12000, 0, 16).unwrap();
    bank.advance(16);
    for delta in [2384, 3600, 3600] {
        bank.advance(delta);
        let track = bank.track(&animation).unwrap();
        println!(
            "ANA039A active-clock elapsed={} frame={} running={}",
            track.elapsed().unwrap(),
            track.current_frame().unwrap(),
            bank.is_running()
        );
        assert!(bank.is_running());
    }
}

fn cross_shake(seconds: f32) -> Vec<u8> {
    let mut bytes = vec![0x67, 3, 2, 0, 0];
    for f in [seconds, 24.0, 24.0, 0.0, 0.0] {
        bytes.extend(f.to_le_bytes());
    }
    bytes.push(2);
    assert_eq!(
        advhd_script::native_shake::ShakeParameters::parse(&bytes[1..])
            .unwrap()
            .wait_mode,
        2
    );
    bytes
}
fn cross_transition(seconds: f32) -> Vec<u8> {
    let mut bytes = vec![0x64, 0, 0x65];
    bytes.extend(5i16.to_le_bytes());
    bytes.push(0);
    bytes.extend(seconds.to_le_bytes());
    bytes.extend(0.0f32.to_le_bytes());
    bytes.extend([2, 0]);
    assert_eq!(
        advhd_script::native_effects::TransitionParameters::parse(&bytes[3..])
            .unwrap()
            .mode,
        2
    );
    bytes
}

#[test]
#[ignore = "constructed cross-effect callback scripts using licensed original archives"]
fn callback_cross_effect_waits_real_resources() {
    for kind in [
        FixtureKind::CrossOldShake,
        FixtureKind::CrossOldTransition,
        FixtureKind::CrossNewShake,
        FixtureKind::CrossNewTransition,
        FixtureKind::CrossWindow,
        FixtureKind::CrossWindowNoYield,
    ] {
        let (files, _fixture, callback_pc) = fixture_variant(false, kind);
        let old = matches!(
            kind,
            FixtureKind::CrossOldShake | FixtureKind::CrossOldTransition
        );
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0u32);
        let consumed = Cell::new(false);
        let b = Cell::new(false);
        let capture = RefCell::new(None::<Frame>);
        let transition_mid = Cell::new(false);
        let transition_end = Cell::new(false);
        println!("round107 {kind:?} callback_text_pc={callback_pc}");
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _render| {
                let script = String::from_utf16(&text.script).unwrap();
                println!(
                    "round107 {kind:?} tick={} T {script}:{}",
                    ticks.get(),
                    wait.next_pc
                );
                let page = pages.get();
                pages.set(page + 1);
                if !old && page == 0 {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                } else if page == u32::from(!old) {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CALLBACK_TEST", callback_pc)
                    );
                    if kind == FixtureKind::CrossWindow {
                        assert_eq!(
                            ticks.get(),
                            535,
                            "yielding window must defer PNA until old text input"
                        );
                    }
                    if kind == FixtureKind::CrossWindowNoYield {
                        assert_eq!(
                            ticks.get(),
                            500,
                            "non-yielding window starts PNA in callback first batch"
                        );
                    }
                } else {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CO_01", if old { 2278 } else { 2323 })
                    );
                    return false;
                }
                can_continue
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1600);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = pages.get() > u32::from(!old)
                            || (!old && ticks.get() >= 160 && !consumed.get());
                        if *advance {
                            consumed.set(true);
                        }
                    }
                    SceneUpdate::AnimationWait { script, pc, .. } if script == "CALLBACK_TEST" => {
                        println!("round107 {kind:?} tick={} B {script}:{pc}", ticks.get());
                        b.set(true);
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::Capture { render, .. }
                        if kind == FixtureKind::CrossNewTransition =>
                    {
                        *capture.borrow_mut() = Some(render())
                    }
                    SceneUpdate::CapturedTransitionProgress {
                        progress,
                        complete,
                        target: Some(render),
                        ..
                    } if kind == FixtureKind::CrossNewTransition => {
                        if (0.45..0.55).contains(&progress) && !transition_mid.get() {
                            let target = render();
                            let source = capture.borrow();
                            let source = source.as_ref().unwrap();
                            let mid = source.compose_transition(
                                &target,
                                advhd_probe::CapturedTransition::DiagonalStripeWipe,
                                progress,
                            );
                            assert_ne!(
                                source.argb, target.argb,
                                "capture and shifted real target must differ"
                            );
                            assert_ne!(mid.argb, source.argb);
                            assert_ne!(mid.argb, target.argb);
                            let changed = |a: &Frame, b: &Frame| {
                                a.argb.iter().zip(&b.argb).filter(|(a, b)| a != b).count()
                            };
                            println!("round107 new-transition progress={progress} capture_target_diff_pixels={} middle_capture_diff_pixels={} middle_target_diff_pixels={}",changed(source,&target),changed(&mid,source),changed(&mid,&target));
                            transition_mid.set(true);
                        }
                        if complete {
                            let target = render();
                            assert_ne!(capture.borrow().as_ref().unwrap().argb, target.argb);
                            transition_end.set(true);
                        }
                    }
                    _ => {}
                }
                true
            }
        ));
        if kind == FixtureKind::CrossNewTransition {
            assert!(transition_mid.get() && transition_end.get());
        }
        assert!(b.get(), "new PNA must publish an actual B boundary");
        assert_eq!(pages.get(), if old { 2 } else { 3 });
    }
}

#[test]
#[ignore = "constructed old shake callback timer with licensed scene pixels"]
fn callback_old_shake_timer_publishes_motion_and_restores_final_frame() {
    let (files, _fixture, callback_pc) = fixture_variant(false, FixtureKind::CrossOldShakeTimer);
    let ticks = Cell::new(0u32);
    let motions = Cell::new(0u32);
    let changed = Cell::new(false);
    let previous = RefCell::new(None::<Frame>);
    let final_motion = RefCell::new(None::<Frame>);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, _can_continue, render| {
            assert_eq!(String::from_utf16(&text.script).unwrap(), "CALLBACK_TEST");
            assert_eq!(wait.next_pc, callback_pc);
            assert_eq!(ticks.get(), 375);
            assert!(motions.get() > 10);
            assert!(changed.get());
            assert_eq!(
                final_motion.borrow().as_ref().unwrap().argb,
                render().argb,
                "last shake frame must clear the transform before T"
            );
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => ticks.set(ticks.get() + 1),
                SceneUpdate::Motion { render, .. } => {
                    let frame = render();
                    if let Some(old) = previous.borrow().as_ref() {
                        if old.argb != frame.argb {
                            changed.set(true);
                        }
                    }
                    *previous.borrow_mut() = Some(frame.clone());
                    *final_motion.borrow_mut() = Some(frame);
                    motions.set(motions.get() + 1);
                }
                _ => {}
            }
            true
        }
    ));
}

#[test]
#[ignore = "constructed callback stop-current-cycle with licensed original archives"]
fn callback_stop_shake_preserves_cycle_and_restores_source() {
    for kind in [FixtureKind::CrossStopShake, FixtureKind::CrossStopShakeText] {
        let (files, _fixture, callback_pc) = fixture_variant(false, kind);
        let with_text = kind == FixtureKind::CrossStopShakeText;
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0u32);
        let old_consumed = Cell::new(false);
        let boundary = Cell::new(false);
        assert_eq!(callback_pc, 55);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                let script = String::from_utf16(&text.script).unwrap();
                let page = pages.get();
                pages.set(page + 1);
                println!(
                    "round108 {kind:?} tick={} T {script}:{}",
                    ticks.get(),
                    wait.next_pc
                );
                if with_text && page == 0 {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                } else if page == u32::from(with_text) {
                    assert_eq!((script.as_str(), wait.next_pc), ("CALLBACK_TEST", 55));
                    assert_eq!(
                        ticks.get(),
                        500,
                        "2s root PNA + 6s callback PNA; stopped repeat must not hold for 18s"
                    );
                } else {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CO_01", if with_text { 2323 } else { 2278 })
                    );
                    return false;
                }
                can_continue
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1200);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = pages.get() > u32::from(with_text)
                            || (with_text && ticks.get() >= 160 && !old_consumed.get());
                        if *advance {
                            old_consumed.set(true);
                        }
                    }
                    SceneUpdate::AnimationWait {
                        script: "CALLBACK_TEST",
                        pc,
                        ..
                    } => {
                        assert_eq!(pc, 31);
                        boundary.set(true);
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    _ => {}
                }
                true
            }
        ));
        assert!(boundary.get());
        assert_eq!(pages.get(), if with_text { 3 } else { 2 });
    }
}

#[test]
#[ignore = "original resource E6 child callback scheduling fixture"]
fn parallel_child_callbacks_preserve_root_text_and_resume() {
    for kind in [
        FixtureKind::ParallelCallbackImmediate,
        FixtureKind::ParallelCallbackTimer,
    ] {
        let (files, _fixture, _) = fixture_variant(false, kind);
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0u32);
        let input = Cell::new(false);
        let proof_tail = Cell::new(false);
        let root_tick = Cell::new(0u32);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
                println!("round109 {kind:?} T{} tick{}", wait.next_pc, ticks.get());
                let n = pages.get();
                pages.set(n + 1);
                if n == 0 {
                    assert_eq!(wait.next_pc, 2278);
                    root_tick.set(ticks.get());
                    can_continue
                } else if n == 1 {
                    assert_eq!(wait.next_pc, 2323);
                    assert!(ticks.get() >= 400);
                    assert!(proof_tail.get());
                    can_continue
                } else {
                    assert_eq!(wait.next_pc, 3301);
                    false
                }
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1200);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = pages.get() >= 2 || (ticks.get() >= 400 && !input.get());
                        if *advance {
                            input.set(true);
                        }
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::Capture { .. } if pages.get() == 1 && ticks.get() > 0 => {
                        assert!(!proof_tail.replace(true));
                        assert_eq!(
                            ticks.get() - root_tick.get(),
                            if kind == FixtureKind::ParallelCallbackImmediate {
                                125
                            } else {
                                250
                            }
                        );
                        println!("round109 {kind:?} proof tail capture PC1338 tick{}: original01 passed shared flag950 written only by CALLBACK_TEST; callback returned into child tail",ticks.get());
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(pages.get(), 3);
        assert!(input.get());
        assert!(proof_tail.get());
    }
}

#[test]
#[ignore = "original resources callback creates E6 lifecycle"]
fn callback_creates_parallel_and_returns_through_old_root_timer() {
    for kind in [
        FixtureKind::CallbackCreatesParallelTimer,
        FixtureKind::CallbackCreatesParallelText,
    ] {
        let (files, _fixture, _) = fixture_variant(false, kind);
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0u32);
        let proof = Cell::new(false);
        let callback_page = Cell::new(false);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                let script = String::from_utf16(&text.script).unwrap();
                println!(
                    "round110 {kind:?} {script} T{} tick{}",
                    wait.next_pc,
                    ticks.get()
                );
                if script == "CALLBACK_TEST" {
                    assert_eq!(kind, FixtureKind::CallbackCreatesParallelText);
                    assert!(!callback_page.replace(true));
                    assert_eq!(wait.next_pc, 109);
                    assert_eq!(ticks.get(), 125);
                    return can_continue;
                }
                assert_eq!(script, "CO_01");
                let page = pages.get();
                pages.set(page + 1);
                assert!(proof.get());
                assert_eq!(ticks.get(), [501, 501, 578][page as usize]);
                assert_eq!(wait.next_pc, [2278, 2323, 3301][page as usize]);
                page < 2 && can_continue
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1500);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => *advance = ticks.get() >= 300,
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::Capture { .. } if ticks.get() > 150 && pages.get() == 0 => {
                        assert!(!proof.replace(true));
                        assert_eq!(ticks.get(), 170);
                        println!("round110 {kind:?} original01 flag950 gate passed E6 tail capture tick{}", ticks.get());
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(pages.get(), 3);
        assert!(proof.get());
        assert_eq!(
            callback_page.get(),
            kind == FixtureKind::CallbackCreatesParallelText
        );
    }
}

#[test]
#[ignore = "licensed resources E6 intermediate PNA phase and crossed timer waits"]
fn parallel_phase_fixture_preserves_animation_and_old_timer_timeline() {
    let (files, _fixture, callback_pc) = fixture_variant(false, FixtureKind::ParallelPhaseTimer);
    assert_eq!(callback_pc, 27);
    let ticks = Cell::new(0u32);
    let pages = Cell::new(0usize);
    let root_tick = Cell::new(0u32);
    let tail_tick = Cell::new(None);
    let root_id = Cell::new(None);
    let nested_phases = Cell::new(0u32);
    let old_only_phases = Cell::new(0u32);
    let samples = RefCell::new(Vec::<(u32, u64, Frame)>::new());
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            phase_checkpoint_enabled: true,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
            let page = pages.get();
            assert_eq!(wait.next_pc, [2278, 2323, 3301][page]);
            println!("round111 phase root T{} tick{}", wait.next_pc, ticks.get());
            if page == 0 {
                root_tick.set(ticks.get());
                root_id.set(Some(wait.id));
            } else {
                assert_eq!(tail_tick.get(), Some(root_tick.get() + 500));
                assert!(ticks.get() >= root_tick.get() + 625);
            }
            pages.set(page + 1);
            page < 2 && can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 1500);
                    if pages.get() == 1 && [125, 313].contains(&(ticks.get() - root_tick.get())) {
                        println!("round111 phase timeline tick{}: PNA2s/nested3s threshold; root still held, tail={:?}", ticks.get(), tail_tick.get());
                        assert!(tail_tick.get().is_none());
                    }
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = pages.get() >= 2 || ticks.get() >= root_tick.get() + 625;
                }
                SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                SceneUpdate::ParallelPhase {
                    id,
                    can_checkpoint,
                    render,
                    ..
                } => {
                    assert_eq!(pages.get(), 1, "old root phase must stop before T2323");
                    assert_eq!(Some(id), root_id.get());
                    assert!(can_checkpoint);
                    let relative = ticks.get() - root_tick.get();
                    if (125..313).contains(&relative) {
                        nested_phases.set(nested_phases.get() + 1);
                    }
                    if (313..500).contains(&relative) {
                        old_only_phases.set(old_only_phases.get() + 1);
                    }
                    if [32, 75].contains(&relative) {
                        let tick = ticks.get() - root_tick.get();
                        if samples.borrow().iter().all(|(t, _, _)| *t != tick) {
                            let frame = render();
                            let hash = frame
                                .argb
                                .iter()
                                .flat_map(|p| p.to_le_bytes())
                                .fold(0xcbf29ce484222325u64, |h, b| {
                                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                                });
                            println!("round111 phase render relative_tick{tick} elapsed_ms{} fnv1a64={hash:016x}", tick * 16);
                            samples.borrow_mut().push((tick, hash, frame));
                        }
                    }
                }
                SceneUpdate::Capture { .. }
                    if pages.get() == 1 && ticks.get() > root_tick.get() =>
                {
                    assert!(tail_tick.replace(Some(ticks.get())).is_none());
                    assert_eq!(ticks.get() - root_tick.get(), 500);
                    println!("round111 phase tailCapture PC1338 tick{}: flag950 original01 gate passed; old ec8s controls return after nested3s", ticks.get());
                }
                SceneUpdate::CheckpointAvailability(false) if pages.get() == 1 => {
                    println!("round111 phase checkpoint disabled tick{}", ticks.get());
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(pages.get(), 3);
    assert!(nested_phases.get() > 0);
    assert!(old_only_phases.get() > 0);
    println!("round111 phase constant root id {:?}, nested-block phase observations={}, old-only threshold observations={}; no phase after T2323", root_id.get(), nested_phases.get(), old_only_phases.get());
    let samples = samples.borrow();
    assert_eq!(samples.len(), 2);
    assert_ne!(
        samples[0].2.argb, samples[1].2.argb,
        "PNA phases must change actual rendered pixels"
    );
    println!("round111 phase PNA samples differ across512/1200ms; nested completion threshold313 is inferred from operands and16ms ticks, no direct timer completion event is exposed; tail500 and user input625 are observed");
}

#[test]
#[ignore = "licensed active shake, transition and text-free scene phase fixtures"]
fn scene_phase_fixtures_preserve_active_effects_and_text_free_waits() {
    for (kind, prefix) in [
        (FixtureKind::ScenePhaseShake, "round112-scene-shake"),
        (FixtureKind::PnaInputBeforeText, "round112-scene-pure"),
    ] {
        let (files, fixture, callback_pc) = fixture_variant(false, kind);
        if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
            let output = PathBuf::from(output);
            fs::copy(
                fixture.0.join("AdvHD.cmv"),
                output.join(format!("{prefix}-opening.arc")),
            )
            .unwrap();
            fs::copy(
                fixture.0.join("Rio.arc"),
                output.join(format!("{prefix}-calls.arc")),
            )
            .unwrap();
        }
        let pure = kind == FixtureKind::PnaInputBeforeText;
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0usize);
        let root_id = Cell::new(None);
        let animation_id = Cell::new(None);
        let samples = RefCell::new(Vec::<(u32, Frame)>::new());
        let phase_count = Cell::new(0u32);
        println!("round112 {prefix} callback_text_pc={callback_pc}");
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                phase_checkpoint_enabled: true,
                scene_phase_checkpoint_enabled: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                let script = String::from_utf16(&text.script).unwrap();
                println!(
                    "round112 {prefix} tick{} T {script}:{}",
                    ticks.get(),
                    wait.next_pc
                );
                let page = pages.get();
                pages.set(page + 1);
                if !pure && page == 0 {
                    assert_eq!((script.as_str(), wait.next_pc), ("CO_01", 2278));
                    root_id.set(Some(wait.id));
                } else if page == usize::from(!pure) {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CALLBACK_TEST", callback_pc)
                    );
                    assert_eq!(ticks.get(), 875);
                    assert_eq!(samples.borrow().len(), 2);
                } else {
                    assert_eq!(
                        (script.as_str(), wait.next_pc),
                        ("CO_01", if pure { 2278 } else { 2323 })
                    );
                    return false;
                }
                can_continue
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 1500);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => *advance = ticks.get() >= 350,
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::AnimationWait { script, pc, id, .. }
                        if pure && script == "CALLBACK_TEST" =>
                    {
                        assert_eq!(pc, 29);
                        assert_eq!(ticks.get(), 125);
                        animation_id.set(Some(id));
                        assert_eq!(pages.get(), 0);
                        println!(
                            "round112 {prefix} B {script}:{pc} id{id} tick{}",
                            ticks.get()
                        );
                    }
                    SceneUpdate::AnimationWait { script, pc, id, .. } => {
                        println!(
                            "round112 {prefix} B {script}:{pc} id{id} tick{} root_pages{}",
                            ticks.get(),
                            pages.get()
                        );
                    }
                    SceneUpdate::ParallelPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        ..
                    } if !pure && pages.get() == 1 && (125..350).contains(&ticks.get()) => {
                        assert_eq!(Some(id), root_id.get());
                        assert!(can_checkpoint);
                        phase_count.set(phase_count.get() + 1);
                        if [200, 250].contains(&ticks.get())
                            && samples.borrow().iter().all(|(t, _)| *t != ticks.get())
                        {
                            let target = render();
                            assert_eq!(
                                target.argb,
                                render().argb,
                                "checkpoint rendering must retain shake RNG position"
                            );
                            assert!(transition.is_none());
                            let frame = target;
                            samples.borrow_mut().push((ticks.get(), frame));
                        }
                    }
                    SceneUpdate::AnimationPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        ..
                    } if pure && Some(id) == animation_id.get() => {
                        assert_eq!(Some(id), animation_id.get());
                        assert!(can_checkpoint);
                        assert!(transition.is_none());
                        assert_eq!(pages.get(), 0);
                        phase_count.set(phase_count.get() + 1);
                        if [200, 650].contains(&ticks.get())
                            && samples.borrow().iter().all(|(t, _)| *t != ticks.get())
                        {
                            let frame = render();
                            assert!(frame.argb == render().argb);
                            samples.borrow_mut().push((ticks.get(), frame));
                        }
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(pages.get(), if pure { 2 } else { 3 });
        assert!(phase_count.get() > 2);
        let samples = samples.borrow();
        assert_eq!(samples.len(), 2);
        for (tick, frame) in samples.iter() {
            assert_eq!((frame.width, frame.height), (1280, 720));
            assert!(frame.argb.iter().any(|pixel| *pixel != -16777216));
            let hash = frame
                .argb
                .iter()
                .flat_map(|p| p.to_le_bytes())
                .fold(0xcbf29ce484222325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            println!("round112 {prefix} tick{tick} visible1280x720 fnv1a64={hash:016x}");
        }
        assert!(samples[0].1.argb != samples[1].1.argb);
        println!("round112 {prefix} phase_observations={} two visible phase samples differ; callback T tick875; no PNA input consumed", phase_count.get());
    }
}

#[test]
#[ignore = "licensed independent mode0 asynchronous transition and root text phase"]
fn scene_phase_independent_async_transition_advances_without_other_waits() {
    let (files, fixture, _) = fixture_variant(false, FixtureKind::ScenePhaseTransitionAsync);
    let window_enabled = std::env::var_os("ADVHD_SCENE_WINDOW_EFFECTS").is_some();
    if window_enabled {
        let original = OpeningFiles::from_env();
        fs::copy(
            original.calls.parent().unwrap().join("Script.arc"),
            fixture.0.join("Script.arc"),
        )
        .unwrap();
    }
    if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
        let output = PathBuf::from(output);
        fs::copy(
            fixture.0.join("AdvHD.cmv"),
            output.join("round112-scene-transition-opening.arc"),
        )
        .unwrap();
        fs::copy(
            fixture.0.join("Rio.arc"),
            output.join("round112-scene-transition-calls.arc"),
        )
        .unwrap();
    }
    let ticks = Cell::new(0u32);
    let pages = Cell::new(0usize);
    let root = Cell::new(None);
    let root_tick = Cell::new(0u32);
    let capture = RefCell::new(None::<Frame>);
    let samples = RefCell::new(Vec::<(u32, f32, Frame)>::new());
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            phase_checkpoint_enabled: true,
            scene_phase_checkpoint_enabled: true,
            window_effects_enabled: window_enabled,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, render| {
            let script = String::from_utf16(&text.script).unwrap();
            println!(
                "round112 independent async tick{} T {script}:{}",
                ticks.get(),
                wait.next_pc
            );
            assert_eq!(script, "CO_01");
            let page = pages.get();
            pages.set(page + 1);
            assert_eq!(wait.next_pc, [2278, 2323][page]);
            if page == 0 {
                if !window_enabled {
                    assert_eq!(ticks.get(), 0);
                }
                root_tick.set(ticks.get());
                let frame = render();
                println!(
                    "round112 async initial window={window_enabled} nonblack_pixels={}",
                    frame.argb.iter().filter(|p| **p != -16777216).count()
                );

                root.set(Some(wait.id));
                can_continue
            } else {
                assert!(ticks.get() >= 400);
                false
            }
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 600);
                }
                SceneUpdate::Capture { render, .. } => {
                    let frame = render();
                    let count = frame.argb.iter().filter(|p| **p != -16777216).count();
                    println!("round112 capture raw nonblack_pixels={count}");
                    assert_eq!(count, 0, "STILL has not received its first tick at capture");
                    *capture.borrow_mut() = Some(frame);
                }
                SceneUpdate::PollParallelText { advance, .. } => {
                    *advance = ticks.get() >= root_tick.get() + 400
                }
                SceneUpdate::ParallelPhase {
                    id,
                    can_checkpoint,
                    transition,
                    render,
                    ..
                } if [200, 250].contains(&(ticks.get() - root_tick.get()))
                    && samples
                        .borrow()
                        .iter()
                        .all(|(tick, _, _)| *tick != ticks.get()) =>
                {
                    assert_eq!(Some(id), root.get());
                    assert!(can_checkpoint);
                    let Some(advhd_probe::ScenePhaseTransition::Captured { progress }) = transition
                    else {
                        panic!("mode0 async transition metadata required");
                    };
                    assert!((0.0..1.0).contains(&progress));
                    let target = render();
                    assert!(target.argb == render().argb);
                    let source = capture.borrow();
                    let source = source.as_ref().unwrap();
                    assert!(source.argb != target.argb);
                    let bbox = |frame: &Frame| {
                        let points: Vec<_> = frame
                            .argb
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| **p != -16777216)
                            .map(|(i, _)| (i % frame.width as usize, i / frame.width as usize))
                            .collect();
                        (!points.is_empty()).then(|| {
                            (
                                points.iter().map(|p| p.0).min().unwrap(),
                                points.iter().map(|p| p.1).min().unwrap(),
                                points.iter().map(|p| p.0).max().unwrap(),
                                points.iter().map(|p| p.1).max().unwrap(),
                                points.len(),
                            )
                        })
                    };
                    println!(
                        "round112 phase source_bbox={:?} target_bbox={:?}",
                        bbox(source),
                        bbox(&target)
                    );
                    // Exact progress bits recorded in the failed device sample.
                    let black_sample_end = f32::from_bits(0x3f03126f);
                    for observed in [
                        0.0,
                        0.4,
                        0.43733335,
                        black_sample_end,
                        0.53333336,
                        0.6666667,
                    ] {
                        let observed_frame = source.compose_transition(
                            &target,
                            advhd_probe::CapturedTransition::VerticalCrop,
                            observed,
                        );
                        let hash = observed_frame
                            .argb
                            .iter()
                            .flat_map(|p| p.to_le_bytes())
                            .fold(0xcbf29ce484222325u64, |h, b| {
                                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                            });
                        println!("round112 recomposed progress={observed:.8} nonblack_bbox={:?} fnv1a64={hash:016x}", bbox(&observed_frame));
                        assert_eq!(
                            bbox(&observed_frame).is_none(),
                            observed <= black_sample_end
                        );
                    }
                    let frame = source.compose_transition(
                        &target,
                        advhd_probe::CapturedTransition::VerticalCrop,
                        progress,
                    );

                    assert!(frame.argb.iter().any(|p| *p != -16777216));
                    println!(
                        "round112 independent async tick{} progress{progress} visible1280x720",
                        ticks.get()
                    );
                    samples.borrow_mut().push((ticks.get(), progress, frame));
                }
                _ => {}
            }
            true
        }
    ));
    assert_eq!(pages.get(), 2);
    let samples = samples.borrow();
    assert_eq!(samples.len(), 2);
    assert!(samples[0].1 < samples[1].1);
    assert!(samples[0].2.argb != samples[1].2.argb);
}

fn mixed_phase_frame(
    source: &Frame,
    render: &dyn Fn() -> Frame,
    transition: Option<advhd_probe::ScenePhaseTransition>,
    finish: Option<&dyn Fn(Frame) -> Frame>,
) -> (Frame, bool) {
    let target = render();
    assert!(
        target.argb == render().argb,
        "raw phase rendering resampled RNG"
    );
    let compose = |target: &Frame| match transition {
        Some(advhd_probe::ScenePhaseTransition::Captured { progress }) => source
            .compose_transition(
                target,
                advhd_probe::CapturedTransition::VerticalCrop,
                progress,
            ),
        Some(advhd_probe::ScenePhaseTransition::Masked { .. }) => {
            panic!("fixture requires effect36")
        }
        None => target.clone(),
    };
    let composed = compose(&target);
    if let Some(finish) = finish {
        let frame = finish(composed.clone());
        assert!(
            frame.argb == finish(composed).argb,
            "finish_render resampled RNG"
        );
        assert!(target.argb == render().argb);
        let order_diff = transition.is_some() && frame.argb != compose(&finish(target)).argb;
        (frame, order_diff)
    } else {
        (composed, false)
    }
}

#[test]
#[ignore = "licensed mixed stage2 shake/transition and inner48 phase fixtures"]
fn mixed_scene_phase_fixtures_preserve_order_and_independent_remaining_waits() {
    let cases = [
        (
            FixtureKind::MixedTextTransitionFirst,
            "round113-scene-transition-first",
            8.0f32,
            6.0f32,
            false,
        ),
        (
            FixtureKind::MixedTextShakeFirst,
            "round113-scene-shake-first",
            6.0,
            8.0,
            false,
        ),
        (
            FixtureKind::MixedInnerAnimation,
            "round113-scene-inner",
            6.0,
            4.0,
            true,
        ),
    ];
    let fixtures: Vec<_> = cases
        .into_iter()
        .map(|(kind, prefix, shake, transition, inner)| {
            let (files, fixture, _) = fixture_variant(false, kind);
            if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
                let output = PathBuf::from(output);
                fs::copy(
                    fixture.0.join("AdvHD.cmv"),
                    output.join(format!("{prefix}-opening.arc")),
                )
                .unwrap();
                fs::copy(
                    fixture.0.join("Rio.arc"),
                    output.join(format!("{prefix}-calls.arc")),
                )
                .unwrap();
            }
            let archive_bytes = fs::read(&files.opening).unwrap();
            let archive = WillV2Archive::parse(&archive_bytes).unwrap();
            let entry = archive
                .entries()
                .iter()
                .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
                .unwrap();
            let body: Vec<_> = Footer8Envelope::split_raw(entry.raw_payload())
                .unwrap()
                .encoded_body
                .iter()
                .map(|b| b.rotate_right(2))
                .collect();
            let mut decoder =
                advhd_script::Decoder::new(&body, advhd_script::Profile::AdvHd19910Candidate);
            let mut opcodes = Vec::new();
            while let Some(i) = decoder.next_instruction().unwrap() {
                if i.pc < 10269 {
                    continue;
                }
                println!(
                    "round113 {prefix} PC{} op{:02x} operands={:02x?}",
                    i.pc, i.opcode, i.operands
                );
                opcodes.push(i.opcode);
                match i.opcode {
                    0x64 => assert_eq!(i.operands, [0]),
                    0x67 => assert_eq!(
                        advhd_script::native_shake::ShakeParameters::parse(i.operands).unwrap(),
                        advhd_script::native_shake::ShakeParameters {
                            kind: 3,
                            stage: 2,
                            repeats: 0,
                            seconds: shake,
                            values: [24., 24., 0., 0.],
                            wait_mode: 0
                        }
                    ),
                    0x46 => {
                        assert_eq!(&i.operands[..8], b"st03\0\x00\x00\x00");
                        assert_eq!(
                            f32::from_le_bytes(i.operands[8..12].try_into().unwrap()),
                            80.0
                        );
                        assert!(i.operands[12..].iter().all(|b| *b == 0));
                    }
                    0x65 => assert_eq!(
                        advhd_script::native_effects::TransitionParameters::parse(i.operands)
                            .unwrap(),
                        advhd_script::native_effects::TransitionParameters {
                            effect_index: 36,
                            style: 0,
                            primary: transition,
                            secondary: 0.,
                            mode: 0,
                            resource: b""
                        }
                    ),
                    0x47 => assert_eq!(
                        advhd_script::native_animation::AnimationParameters::parse(i.operands)
                            .unwrap(),
                        advhd_script::native_animation::AnimationParameters {
                            layer_name: b"st03",
                            animation_name: b"MIXED",
                            group: 1,
                            curve: 0,
                            indirect_mask: 0,
                            values: [160., 0., 0., 0.],
                            duration_seconds: 8.,
                            repeat: 0,
                            delay_seconds: 0.
                        }
                    ),
                    0x48 => assert_eq!(
                        advhd_script::native_animation::AnimationWaitParameters::parse(i.operands)
                            .unwrap(),
                        advhd_script::native_animation::AnimationWaitParameters {
                            layer_name: b"st03",
                            animation_name: b"MIXED",
                            repeat_override: 0,
                            wait_mode: 2,
                            flag: 0,
                            callback: b""
                        }
                    ),
                    0x06 => {
                        assert_eq!(i.operands, 2220u32.to_le_bytes());
                        break;
                    }
                    _ => panic!("unexpected mixed fixture opcode"),
                }
            }
            assert_eq!(
                opcodes,
                if inner {
                    vec![0x64, 0x67, 0x46, 0x65, 0x47, 0x48, 0x06]
                } else {
                    vec![0x64, 0x67, 0x46, 0x65, 0x06]
                }
            );
            (kind, prefix, files, fixture, inner)
        })
        .collect();
    for (kind, prefix, files, _fixture, inner) in fixtures {
        let ticks = Cell::new(0u32);
        let pages = Cell::new(0usize);
        let boundary_id = Cell::new(None);
        let capture = RefCell::new(None::<Frame>);
        let samples = RefCell::new(Vec::<(u32, Frame)>::new());
        let observed = RefCell::new(Vec::<u32>::new());
        let order_diff = Cell::new(false);
        let sample_ticks: &[u32] = if inner {
            &[150, 200]
        } else if kind == FixtureKind::MixedTextTransitionFirst {
            &[250, 420]
        } else {
            &[300, 420]
        };
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                phase_checkpoint_enabled: true,
                scene_phase_checkpoint_enabled: true,
                mixed_scene_phase_checkpoint_enabled: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
                let page = pages.get();
                pages.set(page + 1);
                assert_eq!(wait.next_pc, [2278, 2323][page]);
                println!(
                    "round113 {prefix} tick{} T CO_01:{}",
                    ticks.get(),
                    wait.next_pc
                );
                if page == 0 {
                    assert_eq!(ticks.get(), if inner { 500 } else { 0 });
                    if !inner {
                        boundary_id.set(Some(wait.id));
                    }
                    assert_eq!(samples.borrow().len(), if inner { 2 } else { 0 });
                    can_continue
                } else {
                    assert_eq!(ticks.get(), if inner { 500 } else { 600 });
                    false
                }
            },
            |_| {},
            |event| {
                let mut phase = None;
                match event {
                    SceneUpdate::Tick(_) | SceneUpdate::EffectTick(_) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 800);
                    }
                    SceneUpdate::Capture { render, .. } => {
                        let frame = render();
                        assert!(frame.argb.iter().all(|p| *p == -16777216));
                        *capture.borrow_mut() = Some(frame);
                    }
                    SceneUpdate::PollParallelText { advance, .. } => *advance = ticks.get() >= 600,
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::AnimationWait { script, pc, id, .. } if inner && pc == 10395 => {
                        assert_eq!(script, "CO_01");
                        assert_eq!(ticks.get(), 0);
                        assert_eq!(pages.get(), 0);
                        boundary_id.set(Some(id));
                        println!(
                            "round113 {prefix} B {script}:{pc} id{id} tick{}",
                            ticks.get()
                        );
                    }
                    SceneUpdate::ParallelPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                    } if !inner && pages.get() == 1 => {
                        assert_eq!(Some(id), boundary_id.get());
                        assert!(can_checkpoint);
                        phase = Some((transition, render, finish_render));
                    }
                    SceneUpdate::AnimationPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                        ..
                    } if inner && Some(id) == boundary_id.get() => {
                        assert_eq!(pages.get(), 0);
                        assert!(can_checkpoint);
                        phase = Some((transition, render, finish_render));
                    }
                    _ => {}
                }
                if let Some((transition, render, finish)) = phase {
                    let tick = ticks.get();
                    let milestones = if inner {
                        &[150u32, 200, 300, 400][..]
                    } else {
                        sample_ticks
                    };
                    if milestones.contains(&tick) && !observed.borrow().contains(&tick) {
                        observed.borrow_mut().push(tick);
                        if inner {
                            assert_eq!(transition.is_some(), tick < 250);
                            assert_eq!(finish.is_some(), tick < 375);
                        } else if tick == 420 {
                            assert_eq!(
                                transition.is_some(),
                                kind == FixtureKind::MixedTextShakeFirst
                            );
                            assert_eq!(
                                finish.is_some(),
                                kind == FixtureKind::MixedTextTransitionFirst
                            );
                        } else {
                            assert!(transition.is_some());
                            assert!(finish.is_some());
                        }
                        println!("round113 {prefix} phase tick{tick} transition={transition:?} shake_finish={}",finish.is_some());
                        if sample_ticks.contains(&tick) {
                            let (frame, diff) = mixed_phase_frame(
                                capture.borrow().as_ref().unwrap(),
                                render,
                                transition,
                                finish,
                            );
                            order_diff.set(order_diff.get() || diff);
                            assert_eq!((frame.width, frame.height), (1280, 720));
                            assert!(frame.argb.iter().any(|p| *p != -16777216));
                            let hash = frame
                                .argb
                                .iter()
                                .flat_map(|p| p.to_le_bytes())
                                .fold(0xcbf29ce484222325u64, |h, b| {
                                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                                });
                            println!("round113 {prefix} sampled tick{tick} fnv1a64={hash:016x} final_vs_target_only_diff={diff}");
                            samples.borrow_mut().push((tick, frame));
                        }
                    }
                }
                true
            }
        ));
        assert_eq!(pages.get(), 2);
        assert_eq!(samples.borrow().len(), 2);
        assert!(samples.borrow()[0].1.argb != samples.borrow()[1].1.argb);
        assert!(
            order_diff.get(),
            "must distinguish shake after composition from shaking target only"
        );
        assert_eq!(observed.borrow().len(), if inner { 4 } else { 2 });
    }
}

#[test]
#[ignore = "licensed stage2 active-quake capture history and post-composition phase"]
fn mixed_scene_active_capture_preserves_baked_source_and_cached_finish() {
    let sources = RefCell::new(Vec::<Frame>::new());
    for kind in [
        FixtureKind::PreloadedCaptureControl,
        FixtureKind::MixedActiveCapture,
    ] {
        let active = kind == FixtureKind::MixedActiveCapture;
        let (files, fixture, _) = fixture_variant(false, kind);
        if active {
            if let Some(output) = std::env::var_os("ADVHD_CALLBACK_FIXTURE_DIR") {
                let output = PathBuf::from(output);
                fs::copy(
                    fixture.0.join("AdvHD.cmv"),
                    output.join("round113-scene-active-capture-opening.arc"),
                )
                .unwrap();
                fs::copy(
                    fixture.0.join("Rio.arc"),
                    output.join("round113-scene-active-capture-calls.arc"),
                )
                .unwrap();
            }
        }
        let archive_bytes = fs::read(&files.opening).unwrap();
        let archive = WillV2Archive::parse(&archive_bytes).unwrap();
        let entry = archive
            .entries()
            .iter()
            .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
            .unwrap();
        let body: Vec<_> = Footer8Envelope::split_raw(entry.raw_payload())
            .unwrap()
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder =
            advhd_script::Decoder::new(&body, advhd_script::Profile::AdvHd19910Candidate);
        let mut ops = Vec::new();
        while let Some(i) = decoder.next_instruction().unwrap() {
            if i.pc < 10269 {
                continue;
            }
            println!(
                "round113 active-capture={active} PC{} op{:02x} operands={:02x?}",
                i.pc, i.opcode, i.operands
            );
            ops.push(i.opcode);
            match i.opcode {
                0x11 => {
                    let mut expected = b"pre\0\0".to_vec();
                    expected.extend(0.016f32.to_le_bytes());
                    assert_eq!(i.operands, expected);
                }
                0x12 => assert_eq!(i.operands, b"pre\0\0\0"),
                0x67 => assert_eq!(
                    advhd_script::native_shake::ShakeParameters::parse(i.operands).unwrap(),
                    advhd_script::native_shake::ShakeParameters {
                        kind: 3,
                        stage: 2,
                        repeats: 0,
                        seconds: 8.,
                        values: [24., 24., 0., 0.],
                        wait_mode: 0
                    }
                ),
                0x64 => assert_eq!(i.operands, [0]),
                0x46 => {
                    assert_eq!(&i.operands[..8], b"st03\0\x00\x00\x00");
                    assert_eq!(
                        f32::from_le_bytes(i.operands[8..12].try_into().unwrap()),
                        80.
                    );
                    assert!(i.operands[12..].iter().all(|b| *b == 0));
                }
                0x65 => assert_eq!(
                    advhd_script::native_effects::TransitionParameters::parse(i.operands).unwrap(),
                    advhd_script::native_effects::TransitionParameters {
                        effect_index: 36,
                        style: 0,
                        primary: 6.,
                        secondary: 0.,
                        mode: 0,
                        resource: b""
                    }
                ),
                0x06 => {
                    assert_eq!(i.operands, 2220u32.to_le_bytes());
                    break;
                }
                _ => panic!("unexpected preloaded capture opcode"),
            }
        }
        assert_eq!(
            ops,
            if active {
                vec![0x11, 0x12, 0x67, 0x64, 0x46, 0x65, 0x06]
            } else {
                vec![0x11, 0x12, 0x64, 0x46, 0x65, 0x06]
            }
        );
        let ticks = Cell::new(0u32);
        let initial_wait = Cell::new(None);
        let after_initial_wait = Cell::new(false);
        let preload_ms = Cell::new(0u32);
        let root_tick = Cell::new(0u32);
        let pages = Cell::new(0usize);
        let root = Cell::new(None);
        let sampled = RefCell::new(Vec::<(u32, Frame)>::new());
        let capture = RefCell::new(None::<Frame>);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                phase_checkpoint_enabled: true,
                scene_phase_checkpoint_enabled: true,
                mixed_scene_phase_checkpoint_enabled: true,
                ..ProbeScope::through_composited_transitions()
            },
            |text, wait, can_continue, _| {
                assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
                let page = pages.get();
                pages.set(page + 1);
                assert_eq!(wait.next_pc, [2278, 2323][page]);
                println!(
                    "round113 active-capture={active} tick{} T CO_01:{}",
                    ticks.get(),
                    wait.next_pc
                );
                if page == 0 {
                    assert_eq!(
                        preload_ms.get(),
                        16,
                        "pre timer must advance exactly16ms before quake/capture"
                    );
                    root_tick.set(ticks.get());
                    root.set(Some(wait.id));
                    if active {
                        can_continue
                    } else {
                        false
                    }
                } else {
                    assert_eq!(ticks.get() - root_tick.get(), 600);
                    false
                }
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::Tick(delta) | SceneUpdate::EffectTick(delta) => {
                        ticks.set(ticks.get() + 1);
                        assert!(ticks.get() < 800);
                        if after_initial_wait.get() && capture.borrow().is_none() {
                            preload_ms.set(preload_ms.get() + delta);
                        }
                    }
                    SceneUpdate::AnimationTick(delta)
                        if after_initial_wait.get() && capture.borrow().is_none() =>
                    {
                        preload_ms.set(preload_ms.get() + delta)
                    }
                    SceneUpdate::AnimationWait { pc: 396, id, .. } => initial_wait.set(Some(id)),
                    SceneUpdate::AnimationWaitEnd { id } if Some(id) == initial_wait.get() => {
                        after_initial_wait.set(true)
                    }
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = ticks.get() >= root_tick.get() + 600
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::Capture { render, .. } => {
                        let frame = render();
                        assert!(frame.argb == render().argb);
                        assert!(
                            frame.argb.iter().any(|p| *p != -16777216),
                            "preload tick must select real STILL before capture"
                        );
                        let hash = frame
                            .argb
                            .iter()
                            .flat_map(|p| p.to_le_bytes())
                            .fold(0xcbf29ce484222325u64, |h, b| {
                                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                            });
                        println!("round113 active-capture={active} source_nonblack={} fnv1a64={hash:016x}",frame.argb.iter().filter(|p|**p!=-16777216).count());
                        *capture.borrow_mut() = Some(frame);
                    }
                    SceneUpdate::ParallelPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                    } if active
                        && pages.get() == 1
                        && [150, 250].contains(&(ticks.get() - root_tick.get()))
                        && sampled
                            .borrow()
                            .iter()
                            .all(|(tick, _)| *tick != ticks.get() - root_tick.get()) =>
                    {
                        assert_eq!(Some(id), root.get());
                        assert!(can_checkpoint);
                        assert!(finish_render.is_some());
                        let source = capture.borrow();
                        let source = source.as_ref().unwrap();
                        if ticks.get() - root_tick.get() == 150 {
                            let target = render();
                            let last_visible_row =
                                target.argb.iter().rposition(|p| *p != -16777216).unwrap()
                                    / target.width as usize;
                            println!("round113 midpoint target_last_nonblack_row={last_visible_row} source_nonblack={} target_nonblack={}",source.argb.iter().filter(|p|**p!=-16777216).count(),target.argb.iter().filter(|p|**p!=-16777216).count());
                            // Original51CAA0 at the exact device journal elapsed values
                            // samples only these target bottom rows (including bilinear neighbours).
                            for (elapsed, first_sample_row) in
                                [(3008u32, 716usize), (3072, 692), (3136, 668)]
                            {
                                assert!(last_visible_row < first_sample_row);
                                assert!(target.argb[first_sample_row * target.width as usize..]
                                    .iter()
                                    .all(|p| *p == -16777216));
                                let progress = (f64::from(elapsed) / 6000.0) as f32;
                                let combined = source.compose_transition(
                                    &target,
                                    advhd_probe::CapturedTransition::VerticalCrop,
                                    progress,
                                );
                                assert!(combined.argb.iter().all(|p| *p == -16777216));
                                let finished = finish_render.unwrap()(combined);
                                assert!(finished.argb.iter().all(|p| *p == -16777216));
                                println!("round113 midpoint elapsed{elapsed} progress{progress:.8} target_first_sample_row{first_sample_row} composed_and_finished_nonblack=0");
                            }
                            for elapsed in [2752u32, 3200, 4288, 6000] {
                                let progress = (f64::from(elapsed) / 6000.0) as f32;
                                let combined = source.compose_transition(
                                    &target,
                                    advhd_probe::CapturedTransition::VerticalCrop,
                                    progress,
                                );
                                let finished = finish_render.unwrap()(combined);
                                let visible =
                                    finished.argb.iter().filter(|p| **p != -16777216).count();
                                assert!(visible>0,"temporary midpoint crop must recover visible source/target content");
                                println!("round113 midpoint recovery elapsed{elapsed} progress{progress:.8} finished_nonblack={visible}");
                            }
                            assert!(
                                target.argb == render().argb,
                                "extra midpoint inspection must not change cached draw state"
                            );
                        }
                        let (frame, diff) =
                            mixed_phase_frame(source, render, transition, finish_render);
                        assert!(diff,"active capture still needs one fresh final shake after transition composition");
                        let hash = frame
                            .argb
                            .iter()
                            .flat_map(|p| p.to_le_bytes())
                            .fold(0xcbf29ce484222325u64, |h, b| {
                                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                            });
                        println!("round113 active-capture phase relative_tick{} transition={transition:?} post_vs_target_only_diff={diff} fnv1a64={hash:016x}",ticks.get()-root_tick.get());
                        sampled
                            .borrow_mut()
                            .push((ticks.get() - root_tick.get(), frame));
                    }
                    _ => {}
                }
                true
            }
        ));
        sources.borrow_mut().push(capture.into_inner().unwrap());
        assert_eq!(pages.get(), if active { 2 } else { 1 });
        if active {
            assert_eq!(sampled.borrow().len(), 2);
            assert!(sampled.borrow()[0].1.argb != sampled.borrow()[1].1.argb);
        }
    }
    assert!(
        sources.borrow()[0].argb != sources.borrow()[1].argb,
        "capture made during quake must retain its baked stage2 transform"
    );
}

#[test]
#[ignore = "licensed negative mixed capture during already active asynchronous transition"]
fn mixed_scene_recapture_during_transition_refuses_phase_checkpoint() {
    let (files, _fixture, _) = fixture_variant(false, FixtureKind::MixedUnverifiedRecapture);
    let root = Cell::new(None);
    let captures = Cell::new(0u32);
    let rejected = Cell::new(false);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            phase_checkpoint_enabled: true,
            scene_phase_checkpoint_enabled: true,
            mixed_scene_phase_checkpoint_enabled: true,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            assert_eq!(String::from_utf16(&text.script).unwrap(), "CO_01");
            assert_eq!(wait.next_pc, 2278);
            root.set(Some(wait.id));
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::Capture { .. } => captures.set(captures.get() + 1),
                SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                SceneUpdate::PollParallelText { advance, .. } => *advance = false,
                SceneUpdate::ParallelPhase {
                    id,
                    can_checkpoint,
                    transition,
                    ..
                } => {
                    assert_eq!(Some(id), root.get());
                    assert_eq!(captures.get(), 2);
                    assert!(transition.is_some());
                    assert!(
                        !can_checkpoint,
                        "unverified recapture must not offer a misleading snapshot"
                    );
                    rejected.set(true);
                    println!("round113 active-transition recapture refused root CO_01:2278 id{id}; no save/input requested");
                    return false;
                }
                _ => {}
            }
            true
        }
    ));
    assert!(rejected.get());
}

#[test]
#[ignore = "requires licensed AdvHD resources"]
fn staged_recapture_replaces_active_source_without_restarting_clock() {
    for (kind, name, inner, captures_expected) in [
        (FixtureKind::StagedRecaptureText, "text", false, 2),
        (FixtureKind::StagedRecaptureInner, "inner", true, 2),
        (FixtureKind::StagedRecaptureTwice, "twice", false, 3),
    ] {
        let (files, fixture, _) = fixture_variant(false, kind);
        if let Ok(directory) = std::env::var("ADVHD_ROUND114_FIXTURE_DIR") {
            let directory = PathBuf::from(directory);
            for (source, suffix) in [("AdvHD.cmv", "opening"), ("Rio.arc", "calls")] {
                fs::copy(
                    fixture.0.join(source),
                    directory.join(format!("round114-recapture-{name}-{suffix}.arc")),
                )
                .unwrap();
            }
        }
        let bytes = fs::read(&files.opening).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        let entry = archive
            .entries()
            .iter()
            .find(|e| e.name().eq_ignore_ascii_case("CO_01.ws2"))
            .unwrap();
        let body: Vec<_> = Footer8Envelope::split_raw(entry.raw_payload())
            .unwrap()
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder =
            advhd_script::Decoder::new(&body, advhd_script::Profile::AdvHd19910Candidate);
        while let Some(i) = decoder.next_instruction().unwrap() {
            if i.pc < 10269 {
                continue;
            }
            println!(
                "round114 fixture={name} pc={} next={} op={:02x} operands={:02x?}",
                i.pc, i.next_pc, i.opcode, i.operands
            );
            match i.opcode {
                0x64 => assert_eq!(i.operands, [0]),
                0x65 => {
                    let p = advhd_script::native_effects::TransitionParameters::parse(i.operands)
                        .unwrap();
                    assert_eq!(
                        (p.effect_index, p.style, p.secondary, p.mode),
                        (36, 0, 0.0, 0)
                    );
                    assert!([6.0, 2.0].contains(&p.primary));
                    assert!(p.resource.is_empty());
                }
                0x67 => {
                    let p = advhd_script::native_shake::ShakeParameters::parse(i.operands).unwrap();
                    assert_eq!(
                        (p.kind, p.stage, p.repeats, p.seconds, p.values, p.wait_mode),
                        (3, 2, 0, 8.0, [24.0, 24.0, 0.0, 0.0], 0)
                    );
                }
                0x11 => {
                    let p = advhd_script::native_timers::TimerCreateParameters::parse(i.operands)
                        .unwrap();
                    assert_eq!(p.config, 0);
                    assert!(!p.duration_is_indirect());
                    assert!(matches!(
                        (p.name, p.duration),
                        (b"pre", 0.016) | (b"recap", 1.2) | (b"recap2", 0.8)
                    ));
                }
                0x12 => {
                    let p = advhd_script::native_timers::TimerWaitParameters::parse(i.operands)
                        .unwrap();
                    assert_eq!(p.mode, 0);
                    assert!(p.callback.is_empty());
                    assert!(
                        [b"pre".as_slice(), b"recap".as_slice(), b"recap2".as_slice()]
                            .contains(&p.name)
                    );
                }
                0x06 => break,
                _ => {}
            }
        }
        let source = RefCell::new(None::<Frame>);
        let started = Cell::new(false);
        let ticks = Cell::new(0u32);
        let captures = Cell::new(0);
        let starts = Cell::new(0);
        let complete = Cell::new(None);
        let root_tick = Cell::new(None);
        let boundary = Cell::new(None);
        let samples = RefCell::new(Vec::<(u32, Frame)>::new());
        let prepared_text = RefCell::new(None::<Frame>);
        let boundary_frame = RefCell::new(None::<Frame>);
        let first_phase_checked = Cell::new(false);
        let pages = Cell::new(0);
        let finished_text = Cell::new(false);
        assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &files,
            ProbeScope {
                delegate_audio_playback: true,
                retain_history_checkpoints: false,
                phase_checkpoint_enabled: true,
                scene_phase_checkpoint_enabled: true,
                mixed_scene_phase_checkpoint_enabled: true,
                staged_scene_capture_enabled: true,
                ..ProbeScope::through_composited_transitions()
            },
            |_, wait, can_continue, render| {
                assert_eq!(
                    render().argb,
                    prepared_text
                        .borrow_mut()
                        .take()
                        .expect("T scene prepared")
                        .argb
                );
                pages.set(pages.get() + 1);
                if pages.get() == 1 {
                    assert_eq!(wait.next_pc, 2278);
                    if inner {
                        assert!(ticks.get() >= 575);
                        assert_eq!(samples.borrow().len(), 2);
                    } else {
                        root_tick.set(Some(ticks.get()));
                        boundary.set(Some(wait.id));
                        *boundary_frame.borrow_mut() = Some(render());
                    }
                } else {
                    assert_eq!(wait.next_pc, 2323);
                    finished_text.set(true);
                    return false;
                }
                can_continue
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::TextPhaseTransition {
                        render,
                        finish_render,
                        ..
                    } => {
                        assert!(finish_render.is_none());
                        *prepared_text.borrow_mut() = Some(render());
                    }
                    SceneUpdate::Capture {
                        render,
                        replace_active_source,
                    } => {
                        let image = render();
                        assert_eq!(image.argb, render().argb);
                        assert!(image.argb.iter().any(|p| *p != -16777216));
                        captures.set(captures.get() + 1);
                        if captures.get() > 1 {
                            let Some(advhd_probe::ScenePhaseTransition::Captured { progress }) =
                                replace_active_source
                            else {
                                panic!("active capture did not replace old source")
                            };
                            assert_eq!(progress, (ticks.get() * 16) as f32 / 6000.0);
                            assert_ne!(image.argb, source.borrow().as_ref().unwrap().argb);
                            println!(
                                "round114 {name} recapture{} tick{} progress{progress}",
                                captures.get(),
                                ticks.get()
                            );
                        } else {
                            assert!(replace_active_source.is_none());
                        }
                        *source.borrow_mut() = Some(image);
                    }
                    SceneUpdate::CapturedTransitionStart { effect, .. } => {
                        assert!(matches!(
                            effect,
                            advhd_probe::CapturedTransition::VerticalCrop
                        ));
                        starts.set(starts.get() + 1);
                        assert_eq!(starts.get(), 1);
                        started.set(true);
                        ticks.set(0);
                    }
                    SceneUpdate::Tick(ms)
                    | SceneUpdate::EffectTick(ms)
                    | SceneUpdate::AnimationTick(ms)
                        if started.get() =>
                    {
                        assert_eq!(ms, 16);
                        ticks.set(ticks.get() + 1);
                    }
                    SceneUpdate::CapturedTransitionProgress {
                        progress,
                        complete: done,
                        target,
                        finish_render,
                        ..
                    } => {
                        assert!(
                            finish_render.is_none(),
                            "stage1 effect must use already stage2-shaken target"
                        );
                        assert_eq!(progress, ((ticks.get() * 16) as f32 / 6000.0).min(1.0));
                        let render = target.unwrap();
                        let frame = render();
                        assert_eq!(frame.argb, render().argb);
                        if done {
                            assert!(complete.replace(Some(ticks.get())).is_none());
                        }
                    }
                    SceneUpdate::AnimationWait {
                        id,
                        pc,
                        script,
                        render,
                        finish_render,
                        ..
                    } if inner
                        && pc > 10300
                        && root_tick.get().is_none()
                        && captures.get() == captures_expected =>
                    {
                        println!(
                            "round114 {name} B script{script} pc{pc} id{id} tick{}",
                            ticks.get()
                        );
                        assert!(finish_render.is_none());
                        *boundary_frame.borrow_mut() = Some(render());
                        root_tick.set(Some(ticks.get()));
                        boundary.set(Some(id));
                    }
                    SceneUpdate::ParallelPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                    }
                    | SceneUpdate::AnimationPhase {
                        id,
                        can_checkpoint,
                        transition,
                        render,
                        finish_render,
                        ..
                    } if boundary.get() == Some(id) && samples.borrow().len() < 2 => {
                        let relative = ticks.get() - root_tick.get().unwrap();
                        if relative == 0 {
                            assert_eq!(
                                render().argb,
                                boundary_frame
                                    .borrow()
                                    .as_ref()
                                    .expect("published T/Z frame")
                                    .argb
                            );
                            first_phase_checked.set(true);
                        }
                        if [150, 200].contains(&relative)
                            && samples.borrow().iter().all(|(n, _)| *n != relative)
                        {
                            assert!(can_checkpoint);
                            assert!(finish_render.is_none());
                            let Some(advhd_probe::ScenePhaseTransition::Captured { progress }) =
                                transition
                            else {
                                panic!("lost active original clock")
                            };
                            assert_eq!(progress, (ticks.get() * 16) as f32 / 6000.0);
                            let a = render();
                            let b = render();
                            assert_eq!(a.argb, b.argb);
                            let frame = source.borrow().as_ref().unwrap().compose_transition(
                                &a,
                                advhd_probe::CapturedTransition::VerticalCrop,
                                progress,
                            );
                            assert!(frame.argb.iter().any(|p| *p != -16777216));
                            println!("round114 {name} phase relative{relative} tick{} progress{progress} id{id}",ticks.get());
                            samples.borrow_mut().push((relative, frame));
                        }
                    }
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::PollParallelText { advance, .. } => {
                        *advance = pages.get() > 0 && (inner || ticks.get() >= 600)
                    }
                    _ => {}
                }
                true
            }
        ));
        assert_eq!(captures.get(), captures_expected);
        assert_eq!(starts.get(), 1);
        assert_eq!(complete.get(), Some(375));
        assert!(finished_text.get());
        assert!(first_phase_checked.get());
        let samples = samples.borrow();
        assert_eq!(samples.len(), 2);
        assert_ne!(samples[0].1.argb, samples[1].1.argb);
    }
}

#[test]
#[ignore = "requires licensed AdvHD resources"]
fn staged_shake_only_animation_boundary_explicitly_preserves_history() {
    let (files, _fixture, _) = fixture_variant(false, FixtureKind::StagedShakeOnlyInner);
    let published = Cell::new(false);
    let phase = Cell::new(false);
    let tick = Cell::new(0);
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            phase_checkpoint_enabled: true,
            scene_phase_checkpoint_enabled: true,
            mixed_scene_phase_checkpoint_enabled: true,
            staged_scene_capture_enabled: true,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, _, _| {
            assert_eq!(wait.next_pc, 2278);
            assert!(published.get() && phase.get());
            assert!(tick.get() >= 500);
            false
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait {
                    pc,
                    scene_effect_history,
                    transition,
                    finish_render,
                    ..
                } if pc > 10300 => {
                    assert!(scene_effect_history);
                    assert!(transition.is_none() && finish_render.is_none());
                    published.set(true);
                }
                SceneUpdate::AnimationPhase {
                    scene_effect_history,
                    transition,
                    finish_render,
                    ..
                } if published.get() && tick.get() < 499 => {
                    assert!(scene_effect_history);
                    assert!(transition.is_none() && finish_render.is_none());
                    phase.set(true);
                }
                SceneUpdate::Tick(_)
                | SceneUpdate::AnimationTick(_)
                | SceneUpdate::EffectTick(_)
                    if published.get() =>
                {
                    tick.set(tick.get() + 1)
                }
                SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                SceneUpdate::CapturedTransitionStart { .. } => {
                    panic!("pure quake fixture contains no transition")
                }
                _ => {}
            }
            true
        }
    ));
}

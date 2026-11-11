use advhd_vm::*;
fn wide(s: &[u8]) -> Result<Vec<u16>, &'static str> {
    Ok(s.iter().map(|&b| u16::from(b)).collect())
}
fn register(
    name: &[u8],
    group: u8,
    mask: u8,
    values: [f32; 4],
    duration: f32,
    delay: f32,
) -> Vec<u8> {
    let mut b = b"\x47a\0".to_vec();
    b.extend(name);
    b.extend([0, group, 0, 2, mask]);
    for f in values.into_iter().chain([duration]) {
        b.extend(f.to_le_bytes());
    }
    b.extend(0i16.to_le_bytes());
    b.extend(delay.to_le_bytes());
    b
}
fn start(name: &[u8], replay: i16, wait: u8) -> Vec<u8> {
    let mut b = b"\x48a\0".to_vec();
    b.extend(name);
    b.push(0);
    b.extend(replay.to_le_bytes());
    b.extend([wait, 0, 0]);
    b
}
fn body(mask: u8, fourth: f32, wait: u8) -> Vec<u8> {
    let mut b = register(b"effect", 1, mask, [35.0, 20.0, 0.0, fourth], 0.4, 0.0);
    b.extend(start(b"effect", 0, wait));
    b.extend(b"\x37*\0");
    b
}
fn scene() -> SceneState<StandardGraphic<()>, ()> {
    let mut scene = SceneState::default();
    assert!(scene
        .insert_layer(
            vec![97],
            SceneLayer {
                associated_name: vec![],
                payload: StandardGraphic {
                    secondary_mask: None,
                    secondary_mask_offset: [0.0; 2],
                    source_rect: None,
                    kind: GraphicKind::Standard,
                    pna: None,
                    identity: GraphicIdentity {
                        archive: vec![],
                        resource: vec![]
                    },
                    enabled: true,
                    option: 0,
                    association_mode: 0,
                    vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                    color: [1.0; 4],
                    effects: Vec::new(),
                    payload: (),
                    animations: Default::default(),
                }
            }
        )
        .is_ok());
    scene
}
#[test]
fn removing_a_named_animation_preserves_its_current_value_and_other_tracks() {
    let mut bytes = register(b"move", 1, 0, [35.0, 20.0, 0.0, 0.0], 0.4, 0.0);
    bytes.extend(start(b"move", 0, 0));
    bytes.extend(register(b"scale", 2, 0, [1.0, 1.0, 0.0, 0.0], 0.4, 0.0));
    bytes.extend(start(b"scale", 0, 0));
    bytes.extend(b"\x58a\0move\0");
    let program = NativeProgram::decode(&bytes, 5).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..4 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    vm.advance_animations(&mut scene, 16, 16, -1);
    let position = scene.layer(&[97]).unwrap().payload.vectors[0];
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    assert_eq!(vm.advance_animations(&mut scene, 400, 16, -1), 1);
    assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[0], position);
    vm.consume_animation_events(|_, name, _| {
        assert_eq!(name, wide(b"scale").unwrap());
        Ok::<(), ()>(())
    })
    .unwrap();
}

#[test]
fn animation_wait_blocks_until_matching_queued_completion_is_consumed() {
    let bytes = body(0, 0.0, 2);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_animation(&mut scene, wide, || {
        Err("must not prepare during registration")
    })
    .unwrap();
    assert_eq!(vm.advance_animations(&mut scene, 1000, 16, -1), 0);
    assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[0], [0.0; 3]);
    let start_pc = vm.control().pc();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Err("prepare failed")),
        Err(AnimationError::Host("prepare failed"))
    ));
    assert_eq!(vm.control().pc(), start_pc);
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap(),
        ScriptStepOutcome::AnimationDispatched {
            batch_end: true,
            ..
        }
    ));
    assert_eq!(
        vm.run(10, |_| None, |_| {}).stop,
        RunStop::WaitingForAnimation
    );
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(
        vm.step_timer(
            wide,
            TimerSettings {
                speed: 0,
                fast: false
            }
        )
        .unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap(),
        0
    );
    assert_eq!(vm.advance_animations(&mut scene, 384, 16, -1), 1);
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Err("aux cleanup failed")),
        Err("aux cleanup failed")
    );
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );

    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(
        scene.layer(&[97]).unwrap().payload.vectors[0],
        [35.0, 20.0, 0.0]
    );
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap(),
        1
    );
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(scene.layer_order().is_empty());
    assert_eq!(vm.advance_animations(&mut scene, 400, 16, -1), 0);
}
#[test]
fn registration_validates_unused_indirect_value_without_mutating_layer_or_pc() {
    let bytes = body(0x10, 999.0, 2);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&p, vec![], vec![1.0], 0).unwrap(),
        2,
    );
    let mut scene = scene();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())),
        Err(AnimationError::Session(SessionError::Control(
            VmError::IndirectNumberIndexOutOfBounds { .. }
        )))
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(!scene
        .layer(&[97])
        .unwrap()
        .payload
        .animations
        .contains(&wide(b"effect").unwrap()));
}
#[test]
fn nonwaiting_animation_dies_with_cleared_layer_without_false_completion() {
    let bytes = body(0, 0.0, 0);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..2 {
        vm.step_animation(&mut scene, wide, || Err("mode zero must not prepare"))
            .unwrap();
    }
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert_eq!(vm.advance_animations(&mut scene, 1000, 1000, -1), 0);
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap(),
        0
    );
}

#[test]
fn unsupported_wait_mode_and_group_stop_before_start_or_registration() {
    let bytes = body(0, 0.0, 1);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || panic!(
            "unsupported mode must not prepare"
        )),
        Err(AnimationError::UnsupportedParameters { .. })
    ));
    assert_eq!(vm.control().pc(), pc);
    assert_eq!(vm.advance_animations(&mut scene, 1000, 1000, -1), 0);
    assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[0], [0.0; 3]);
    let mut bytes = body(0, 0.0, 0);
    bytes[1 + b"a\0effect\0".len()] = 4;
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())),
        Err(AnimationError::UnsupportedParameters { pc: 0 })
    ));
    assert_eq!(vm.control().pc(), 0);
}

#[test]
fn rotation_track_updates_the_native_xyz_axes_and_emits_completion() {
    let mut bytes = register(b"effect", 3, 0, [1.0, 2.0, 12.0, 0.0], 0.36, 0.0);
    bytes.extend(start(b"effect", 0, 0));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..2 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
    assert_eq!(vm.advance_animations(&mut scene, 164, 16, -1), 0);
    let half = scene.layer(&[97]).unwrap().payload.vectors[1];
    for (actual, expected) in half
        .into_iter()
        .zip([1.0, 2.0, 12.0].map(|value| value * std::f32::consts::FRAC_1_SQRT_2))
    {
        assert!((actual - expected).abs() < 1e-6);
    }
    assert_eq!(vm.advance_animations(&mut scene, 180, 16, -1), 1);
    assert_eq!(
        scene.layer(&[97]).unwrap().payload.vectors[1],
        [1.0, 2.0, 12.0]
    );
}

#[test]
fn camera_zoom_wait_uses_camera_event_and_scale_reset() {
    let mut bytes = register(b"effect01", 2, 0, [0.05, 0.05, 0.0, 0.0], 1.0, 0.0);
    bytes.drain(1..3);
    bytes[0] = 0x98;
    let mut wait = start(b"effect01", 0, 2);
    wait.drain(1..3);
    wait[0] = 0x99;
    bytes.extend(wait);
    bytes.extend([0x97, 2, 0, 0]);
    for value in [1.0f32, 1.0, 0.0, 0.0] {
        bytes.extend(value.to_le_bytes());
    }
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_camera_animation(&mut scene, wide).unwrap();
    vm.step_camera_animation(&mut scene, wide).unwrap();
    assert!(vm.has_pending_animation_wait());
    assert_eq!(vm.advance_animations(&mut scene, 500, 500, -1), 0);
    assert!(
        (scene.camera_scale()[0] - (1.0 + 0.05 * std::f32::consts::FRAC_1_SQRT_2)).abs() < 1e-6
    );
    assert_eq!(vm.advance_animations(&mut scene, 500, 500, -1), 1);
    assert_eq!(scene.camera_scale(), [1.05, 1.05]);
    assert_eq!(
        vm.consume_animation_events(|layer, animation, context| {
            assert_eq!(String::from_utf16(layer).unwrap(), "%Camera%");
            assert_eq!(String::from_utf16(animation).unwrap(), "effect01");
            assert_eq!(context, -1);
            Ok::<_, ()>(())
        })
        .unwrap(),
        1
    );
    assert!(!vm.has_pending_animation_wait());
    vm.step_camera_animation(&mut scene, wide).unwrap();
    assert_eq!(scene.camera_scale(), [1.0, 1.0]);
}

#[test]
fn camera_mode_zero_starts_without_registering_a_wait() {
    let mut bytes = register(b"skybox", 2, 0, [0.03, 0.03, 0.0, 0.0], 3.5, 0.0);
    bytes.drain(1..3);
    bytes[0] = 0x98;
    let mut start = start(b"skybox", 0, 0);
    start.drain(1..3);
    start[0] = 0x99;
    bytes.extend(start);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_camera_animation(&mut scene, wide).unwrap();
    vm.step_camera_animation(&mut scene, wide).unwrap();
    assert_eq!(vm.control().pc(), bytes.len());
    assert!(!vm.has_pending_animation_wait());
    assert!(scene.camera_animation_running());
    assert_eq!(vm.advance_animations(&mut scene, 800, 800, -1), 0);
    assert!(scene.camera_scale()[0] > 1.0);
    assert_eq!(vm.advance_animations(&mut scene, 2700, 16, -1), 1);
    assert_eq!(scene.camera_scale(), [1.03, 1.03]);
    assert!(!scene.camera_animation_running());
}

#[test]
fn zero_history_limit_preserves_disabled_history_nonzero_stops() {
    for limit in [0i16, 1, -1] {
        let mut bytes = b"\x57a\0".to_vec();
        bytes.extend(limit.to_le_bytes());
        let program = NativeProgram::decode(&bytes, 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut scene = scene();
        let result = vm.step_animation(&mut scene, wide, || {
            panic!("history setter must not prepare")
        });
        if limit == 0 {
            assert!(result.is_ok());
            assert_eq!(vm.control().pc(), bytes.len());
        } else {
            assert!(
                matches!(result, Err(AnimationError::Bank { error: PositionAnimationError::UnsupportedHistoryLimit(value), .. }) if value == limit)
            );
            assert_eq!(vm.control().pc(), 0);
        }
        assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[0], [0.0; 3]);
    }
}

#[test]
fn group_two_changes_scale_and_emits_one_completion_without_moving_position() {
    let mut bytes = body(0, 0.0, 2);
    bytes[10] = 2; // group after both NUL-terminated names
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    // Original 490750(group=2) -> 424050 oracle, initial scale zero.
    // This fixture starts at one, so the same increments are added to one.
    for (delta, expected, completed) in [
        (16, [3.197668, 2.2558103], 0),
        (100, [16.397871, 9.798783], 0),
        (284, [36.0, 21.0], 1),
        (16, [36.0, 21.0], 0),
    ] {
        assert_eq!(vm.advance_animations(&mut scene, delta, 16, -1), completed);
        let g = &scene.layer(&[97]).unwrap().payload;
        assert_eq!(g.vectors[0], [0.0; 3]);
        assert_eq!(g.vectors[2][2], 1.0);
        for (a, b) in g.vectors[2][..2].iter().zip(expected) {
            assert!((a - b).abs() < 0.00001);
        }
    }
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap(),
        1
    );
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap(),
        0
    );
}

#[test]
fn mixed_position_and_scale_wait_for_every_track_and_replay_together() {
    let name = b"effect";
    let mut bytes = register(name, 2, 0, [2.0, 1.0, 0.0, 0.0], 0.4, 0.0);
    bytes.extend(register(name, 1, 0, [35.0, 20.0, 0.0, 0.0], 0.1, 0.0));
    bytes.extend(register(name, 2, 0, [-1.0, -0.5, 0.0, 0.0], 0.1, 0.02));
    bytes.extend(start(name, 1, 2));
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..3 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
    assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[2], [1.0; 3]);
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    // Original 490750, 425080 and 424050, scale-queue-long/replay=1.
    for (delta, position, scale, completed) in [
        (16, [8.704146, 4.973798], [1.125581, 1.0627905], 0),
        (84, [35.0, 20.0], [1.7653668, 1.3826834], 0),
        (116, [35.0, 20.0], [2.500222, 1.750111], 0),
        (184, [35.0, 20.0], [3.0, 2.0], 0),
        (16, [35.0, 20.0], [3.0, 2.0], 0),
        (104, [35.0, 20.0], [2.0, 1.5], 0),
        (16, [43.704147, 24.973797], [2.125581, 1.5627905], 0),
        (84, [70.0, 40.0], [2.7653668, 1.8826834], 0),
        (116, [70.0, 40.0], [3.500222, 2.250111], 0),
        (184, [70.0, 40.0], [4.0, 2.5], 0),
        (16, [70.0, 40.0], [4.0, 2.5], 0),
        (104, [70.0, 40.0], [3.0, 2.0], 1),
        (400, [70.0, 40.0], [3.0, 2.0], 0),
    ] {
        assert_eq!(vm.advance_animations(&mut scene, delta, 16, -1), completed);
        let layer = &scene.layer(&[97]).unwrap().payload;
        for (&actual, expected) in layer.vectors[0][..2].iter().zip(position) {
            assert!((actual - expected).abs() < 1e-5);
        }
        for (&actual, expected) in layer.vectors[2][..2].iter().zip(scale) {
            assert!((actual - expected).abs() < 1e-5);
        }
        assert!(vm.has_pending_animation_wait());
    }
    assert!(!scene
        .layer(&[97])
        .unwrap()
        .payload
        .animations
        .contains(&wide(name).unwrap()));
    assert_eq!(
        vm.consume_animation_events(|layer, animation, context| {
            assert_eq!(
                (layer, animation, context),
                (&[97][..], &wide(name).unwrap()[..], -1)
            );
            Ok::<(), ()>(())
        }),
        Ok(1)
    );
    assert!(!vm.has_pending_animation_wait());
}

#[test]
fn group_zero_animates_only_alpha_using_fourth_indirect_value() {
    let mut bytes = register(b"effect", 0, 0x10, [9.0, 8.0, 7.0, 0.0], 0.1, 0.0);
    bytes.extend(register(b"effect", 1, 0, [35.0, 20.0, 0.0, 0.0], 0.4, 0.0));
    bytes.extend(start(b"effect", 0, 2));
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&p, vec![], vec![6.0], 0).unwrap(),
        2,
    );
    let mut scene = scene();
    for _ in 0..3 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    // Native alpha-short/replay=0. Alpha is additive and stored without clamping.
    for (delta, x, alpha, completed) in [
        (16, 2.197668, 2.4921393, 0),
        (84, 13.39392, 7.0, 0),
        (116, 26.253887, 7.0, 0),
        (184, 35.0, 7.0, 1),
    ] {
        assert_eq!(vm.advance_animations(&mut scene, delta, 16, -1), completed);
        let layer = &scene.layer(&[97]).unwrap().payload;
        assert!((layer.vectors[0][0] - x).abs() < 1e-5);
        assert_eq!(layer.vectors[2], [1.0; 3]);
        assert_eq!(layer.color[..3], [1.0; 3]);
        assert!((layer.color[3] - alpha).abs() < 1e-5);
    }
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(())),
        Ok(1)
    );
}

#[test]
fn modes_three_and_two_share_a_batch_and_both_completions_are_required() {
    let mut bytes = register(b"long", 1, 0, [35.0, 20.0, 0.0, 0.0], 0.4, 0.0);
    bytes.extend(start(b"long", 0, 3));
    bytes.extend(register(b"short", 2, 0, [2.0, 1.0, 0.0, 0.0], 0.1, 0.0));
    bytes.extend(start(b"short", 0, 2));
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap(),
        ScriptStepOutcome::AnimationDispatched {
            batch_end: false,
            ..
        }
    ));
    assert!(!vm.has_pending_animation_wait());
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap(),
        ScriptStepOutcome::AnimationDispatched {
            batch_end: true,
            ..
        }
    ));
    assert!(vm.has_pending_animation_wait());
    assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
    assert_eq!(vm.advance_animations(&mut scene, 84, 16, -1), 1);
    assert_eq!(
        vm.consume_animation_events(|_, name, _| {
            assert_eq!(name, wide(b"short").unwrap());
            Ok::<(), ()>(())
        }),
        Ok(1)
    );
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(vm.advance_animations(&mut scene, 300, 16, -1), 1);
    assert_eq!(
        vm.consume_animation_events(|_, name, _| {
            assert_eq!(name, wide(b"long").unwrap());
            Ok::<(), ()>(())
        }),
        Ok(1)
    );
    assert!(!vm.has_pending_animation_wait());
}

#[test]
fn timer_closes_mode_three_batch_without_releasing_longer_animation() {
    let mut bytes = register(b"effect", 1, 0, [35.0, 20.0, 0.0, 0.0], 0.3, 0.0);
    bytes.extend(start(b"effect", 0, 3));
    bytes.extend(b"\x11t\0\0");
    bytes.extend(0.2f32.to_le_bytes());
    bytes.extend(b"\x12t\0\x01\0");
    let program = NativeProgram::decode(&bytes, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..2 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    let settings = TimerSettings {
        speed: 0,
        fast: false,
    };
    for _ in 0..2 {
        vm.step_timer(wide, settings).unwrap();
    }
    vm.end_animation_dispatch_batch();
    vm.advance_animations(&mut scene, 16, 16, -1);
    vm.advance_animations(&mut scene, 184, 16, -1);
    vm.advance_timers(200);
    assert_eq!(vm.consume_timer_events(), 1);
    assert!(!vm.has_pending_timer_wait());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(vm.advance_animations(&mut scene, 100, 16, -1), 1);
    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
        .unwrap();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)
    );
}

#[test]
fn mode_three_wait_survives_failed_mode_two_preparation_and_explicit_batch_end() {
    let mut bytes = register(b"first", 1, 0, [35.0, 20.0, 0.0, 0.0], 0.4, 0.0);
    bytes.extend(start(b"first", 0, 3));
    bytes.extend(register(b"second", 2, 0, [2.0, 1.0, 0.0, 0.0], 0.1, 0.0));
    bytes.extend(start(b"second", 0, 2));
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..3 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Err("prepare failed")),
        Err(AnimationError::Host("prepare failed"))
    ));
    assert_eq!(vm.control().pc(), pc);
    assert!(!vm.has_pending_animation_wait());
    vm.end_animation_dispatch_batch();
    vm.end_animation_dispatch_batch();
    assert!(vm.has_pending_animation_wait());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForAnimation
    );
    assert_eq!(vm.advance_animations(&mut scene, 400, 400, -1), 1);
    assert_eq!(scene.layer(&[97]).unwrap().payload.vectors[2], [1.0; 3]);
    assert_eq!(
        vm.consume_animation_events(|_, name, _| {
            assert_eq!(name, wide(b"first").unwrap());
            Ok::<(), ()>(())
        }),
        Ok(1)
    );
    assert!(!vm.has_pending_animation_wait());
    assert_eq!(vm.control().pc(), pc);
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap(),
        ScriptStepOutcome::AnimationDispatched {
            batch_end: true,
            ..
        }
    ));
}

#[test]
fn secondary_mask_offset_and_position_animate_in_one_named_wait() {
    let mut bytes = register(b"effect", 10, 0, [0.0, 30.0, 0.0, 0.0], 0.5, 0.0);
    bytes.extend(register(b"effect", 1, 0, [10.0, 20.0, 0.0, 0.0], 0.5, 0.0));
    bytes.extend(start(b"effect", 0, 2));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..3 {
        vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    }

    assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
    assert_eq!(vm.advance_animations(&mut scene, 234, 16, -1), 0);
    let graphic = &scene.layer(&[97]).unwrap().payload;
    assert!((graphic.secondary_mask_offset[1] - 21.213203).abs() < 0.00001);
    assert!((graphic.vectors[0][0] - 7.071068).abs() < 0.00001);
    assert!(vm.has_pending_animation_wait());

    assert_eq!(vm.advance_animations(&mut scene, 250, 16, -1), 1);
    let graphic = &scene.layer(&[97]).unwrap().payload;
    assert_eq!(graphic.secondary_mask_offset, [0.0, 30.0]);
    assert_eq!(graphic.vectors[0], [10.0, 20.0, 0.0]);
    assert_eq!(
        vm.consume_animation_events(|_, _, _| Ok::<_, ()>(()))
            .unwrap(),
        1
    );
    assert!(!vm.has_pending_animation_wait());
}

#[test]
fn negative_start_override_accumulates_whole_sequence_without_completion() {
    let mut bytes = register(b"effect", 2, 0, [0.2, -0.1, 0.0, 0.0], 0.2, 0.0);
    bytes.extend(start(b"effect", -1, 0));
    bytes.extend(b"\x37*\0");
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    for _ in 0..2 {
        vm.step_animation(&mut scene, wide, || -> Result<(), &'static str> {
            panic!("nonblocking replay cannot prepare a wait")
        })
        .unwrap();
    }
    for cycle in 1..=3 {
        for ticks in [16, 84, 100] {
            assert_eq!(vm.advance_animations(&mut scene, ticks, 16, -1), 0);
        }
        let graphic = &scene.layer(&[97]).unwrap().payload;
        assert!((graphic.vectors[2][0] - (1.0 + 0.2 * cycle as f32)).abs() < 0.00001);
        assert!((graphic.vectors[2][1] - (1.0 - 0.1 * cycle as f32)).abs() < 0.00001);
        assert!(graphic.animations.is_running());
        assert!(!vm.has_pending_animation_wait());
    }
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(scene.layer_order().is_empty());
    assert_eq!(vm.advance_animations(&mut scene, 200, 16, -1), 0);
}

use advhd_vm::*;
fn wide(s: &[u8]) -> Result<Vec<u16>, &'static str> {
    Ok(s.iter().map(|&b| u16::from(b)).collect())
}
fn body(mask: u8, fourth: f32, wait: u8) -> Vec<u8> {
    let mut b = b"\x47a\0effect\0\x01\0\x02".to_vec();
    b.push(mask);
    for f in [35.0f32, 20.0, 0.0, fourth, 0.4] {
        b.extend(f.to_le_bytes());
    }
    b.extend(0i16.to_le_bytes());
    b.extend(0.0f32.to_le_bytes());
    b.extend(b"\x48a\0effect\0\0\0");
    b.extend([wait, 0, 0]);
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
                    payload: (),
                    animations: Default::default(),
                }
            }
        )
        .is_ok());
    scene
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
    let bytes = body(0, 0.0, 3);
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
    bytes[1 + b"a\0effect\0".len()] = 3;
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())),
        Err(AnimationError::UnsupportedParameters { pc: 0 })
    ));
    assert_eq!(vm.control().pc(), 0);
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
fn mixed_target_name_is_rejected_before_advancing_or_altering_position_track() {
    let position = body(0, 0.0, 2);
    let mut scale = position.clone();
    scale[10] = 2;
    let mut bytes = position[..40].to_vec();
    bytes.extend(&scale[..40]);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene();
    vm.step_animation(&mut scene, wide, || Ok(())).unwrap();
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_animation(&mut scene, wide, || Ok(())),
        Err(AnimationError::Bank {
            error: PositionAnimationError::MixedVectorTarget,
            ..
        })
    ));
    assert_eq!(vm.control().pc(), pc);
    assert_eq!(
        scene.layer(&[97]).unwrap().payload.vectors,
        [[0.0; 3], [0.0; 3], [1.0; 3]]
    );
}

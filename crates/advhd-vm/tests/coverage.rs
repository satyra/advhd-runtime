use advhd_vm::*;

#[test]
fn inventories_beyond_first_blocker_without_claiming_host_support() {
    let body = [0x64, 0, 0x16, 0, 0, 4, b'x', 0, 5, 0xff];
    let program = NativeProgram::decode(&body, 20).unwrap();
    let requirements: Vec<_> = program.runtime_requirements().collect();
    assert_eq!(
        requirements.iter().map(|r| r.pc).collect::<Vec<_>>(),
        [0, 2, 5, 8, 9]
    );
    assert_eq!(
        requirements
            .iter()
            .map(|r| r.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::SceneCaptureHost,
            RuntimeRequirement::MessageWindowHost,
            RuntimeRequirement::ScriptResolver,
            RuntimeRequirement::ReturnFrame,
            RuntimeRequirement::Unimplemented,
        ]
    );
}

#[test]
fn unsupported_parameter_variants_are_not_counted_as_control_support() {
    for config in 0..=255u8 {
        for (opcode, width, valid) in [(1, 15, config & 0x3f <= 5), (9, 7, config & 0x7f <= 4)] {
            let mut body = vec![0; width + 1];
            body[0] = opcode;
            body[1] = config;
            let program = NativeProgram::decode(&body, 1).unwrap();
            let actual = program.runtime_requirements().next().unwrap().requirement;
            let expected = if valid {
                RuntimeRequirement::ControlState
            } else if opcode == 1 {
                RuntimeRequirement::UnsupportedCondition(config)
            } else {
                RuntimeRequirement::UnsupportedArithmetic(config)
            };
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn numeric_range_and_source_limited_snapshot_reset_report_their_actual_requirements() {
    let bytes = [0x0d, 0, 0, 1, 0, 0, 0, 0, 0, 0xfd];
    let program = NativeProgram::decode(&bytes, 2).unwrap();
    assert_eq!(
        program
            .runtime_requirements()
            .map(|entry| entry.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::ControlState,
            RuntimeRequirement::Unimplemented
        ]
    );
    let main = program.with_origin("MAINMENU".into());
    assert_eq!(
        main.runtime_requirements()
            .map(|entry| entry.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::ControlState,
            RuntimeRequirement::NativeSnapshotResetHost
        ]
    );
}

#[test]
fn specialized_coverage_matches_parameter_checks_in_the_handlers() {
    use RuntimeRequirement::*;

    fn decode(value: &[u8]) -> Vec<u16> {
        value.iter().copied().map(u16::from).collect()
    }

    struct Host;
    impl advhd_vm::FaceHost for Host {
        type Error = ();

        fn apply_face(&mut self, _: Option<&str>) -> Result<(), ()> {
            Ok(())
        }
    }

    impl GraphicsHost for Host {
        type Payload = ();
        type Error = ();

        fn decode_layer_name(&mut self, name: &[u8]) -> Result<Vec<u16>, ()> {
            Ok(decode(name))
        }
        fn resolve(&mut self, _: &[u16], _: &[u16]) -> Result<ResolvedGraphic, ()> {
            unreachable!()
        }
        fn create_standard(&mut self, _: &GraphicIdentity, _: bool, _: u8) -> Result<(), ()> {
            unreachable!()
        }
        fn has_mos(&mut self, _: &GraphicIdentity) -> Result<bool, ()> {
            unreachable!()
        }
        fn notify_mos(&mut self, _: bool) {
            unreachable!()
        }
    }

    impl PnaAnimationHost for Host {
        fn prepare_pna_frames(&mut self, _: &mut (), _: &[i16], _: bool) -> Result<u32, ()> {
            Ok(0)
        }
    }

    let face = b"\x32face_01\0".to_vec();
    let invalid_face = b"\x32face.png\0".to_vec();
    let mut key = b"\x51layer\0track\0\0\0".to_vec();
    let mut invalid_key = key.clone();
    key.extend(0.0f32.to_le_bytes());
    invalid_key.extend(f32::NAN.to_le_bytes());
    key.push(0);
    invalid_key.push(0);
    let mut playback = b"\x52layer\0track\0".to_vec();
    playback.extend(1.0f32.to_le_bytes());
    playback.extend([0; 8]);
    let mut invalid_playback = playback.clone();
    invalid_playback["\x52layer\0track\0".len() + 10] = 3;
    let mut noise = b"\x56film\0\x05\x01\0".to_vec();
    for value in [0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0] {
        noise.extend(value.to_le_bytes());
    }
    noise.push(1);
    noise.extend([0; 16]);
    noise.extend(b"\x01\0\0layer\0\0\0layer\0\0\0\0\0\0");
    let mut invalid_noise = noise.clone();
    invalid_noise["\x56film\0".len()] = 1;
    let mut shake = vec![0x67, 3, 2, 0, 0];
    for value in [1.0f32, 20.0, 20.0, 0.0, 0.0] {
        shake.extend(value.to_le_bytes());
    }
    let mut invalid_shake = shake.clone();
    shake.push(2);
    invalid_shake.push(1);

    for (body, expected, accepted) in [
        (face, FaceHost, true),
        (invalid_face, UnsupportedFaceParameters, false),
        (key, PnaKeyHost, true),
        (invalid_key, UnsupportedPnaKeyParameters, false),
        (playback, PnaPlaybackHost, true),
        (invalid_playback, UnsupportedPnaPlaybackParameters, false),
        (noise, NamedEffectsHost, true),
        (invalid_noise, UnsupportedNamedEffectParameters, false),
        (shake, SceneShakeHost, true),
        (invalid_shake, UnsupportedSceneShakeParameters, false),
    ] {
        let program = NativeProgram::decode(&body, 1).unwrap();
        assert_eq!(
            program.runtime_requirements().next().unwrap().requirement,
            expected
        );

        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
        let mut scene: SceneState<StandardGraphic<()>, ()> = SceneState::default();
        let mut bank = PnaAnimationBank::default();
        bank.register(
            decode(b"track"),
            PnaKey {
                frame: 0,
                fraction: 0.0,
                flag: false,
            },
        )
        .unwrap();
        assert!(scene
            .insert_layer(
                decode(b"layer"),
                SceneLayer {
                    associated_name: vec![],
                    payload: StandardGraphic {
                        secondary_mask: None,
                        secondary_mask_offset: [0.0; 2],
                        source_rect: None,
                        kind: GraphicKind::Pna,
                        pna: Some(bank),
                        identity: GraphicIdentity {
                            archive: vec![],
                            resource: vec![]
                        },
                        enabled: true,
                        option: 1,
                        association_mode: 0,
                        vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                        color: [1.0; 4],
                        effects: Vec::new(),
                        payload: (),
                        animations: Default::default(),
                    },
                },
            )
            .is_ok());
        let limits = StringLimits {
            max_expansions: 4,
            max_units: 32,
        };
        let success = match body[0] {
            0x32 => vm.step_face(&mut Host).is_ok(),
            0x51 => vm
                .step_pna_key(&mut scene, |name| Ok::<_, ()>(decode(name)), limits)
                .is_ok(),
            0x52 => vm
                .step_pna_playback(&mut scene, &mut Host, limits, 16)
                .is_ok(),
            0x56 => vm
                .step_noise(&mut noise::NamedEffects::default(), decode)
                .is_ok(),
            0x67 => vm
                .step_scene_shake(TransitionSettings {
                    speed: 0,
                    first_tick_cap: 16,
                })
                .is_ok(),
            _ => unreachable!(),
        };
        assert_eq!(success, accepted, "{expected:?}");
        assert_eq!(vm.control().pc(), if accepted { body.len() } else { 0 });
    }
}

#[test]
fn choice_coverage_distinguishes_unsupported_availability_and_actions() {
    use RuntimeRequirement::*;

    for (body, expected) in [
        (
            &b"\x0f\x01\x01\0a\0\0\0\0\x07target\0"[..],
            RootChoiceResolver,
        ),
        (
            &b"\x0f\x01\x01\0a\0\x01\0\0\x07target\0"[..],
            UnsupportedChoiceAvailability { id: 1, mode: 1 },
        ),
        (
            &b"\x0f\x01\x01\0a\0\0\0\0\x04target\0"[..],
            UnsupportedChoiceAction { id: 1, opcode: 4 },
        ),
    ] {
        let program = NativeProgram::decode(body, 1).unwrap();
        let entry = program.runtime_requirements().next().unwrap();
        assert_eq!(entry.requirement, expected);
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![true], 0).unwrap(), 0);
        let target = NativeProgram::decode(b"\x71", 1).unwrap();
        assert_eq!(
            vm.choose_script(1, |_| Some(&target)).is_ok(),
            expected == RootChoiceResolver
        );
    }
}

#[test]
fn parallel_coverage_requires_ordered_targets_on_instruction_boundaries() {
    use RuntimeRequirement::*;

    for (split, end, expected) in [
        (11u32, 12u32, ParallelScheduler),
        (9, 12, UnsupportedParallelRange),
        (10, 12, InvalidParallelTarget(10)),
        (11, 13, InvalidParallelTarget(13)),
        (11, 0x8000_0000, UnsupportedParallelRange),
    ] {
        let mut body = vec![0xe6];
        body.extend(split.to_le_bytes());
        body.extend(end.to_le_bytes());
        body.extend([0x37, 0, 0x71, 0x71]);
        let program = NativeProgram::decode(&body, 4).unwrap();
        let entry = program.runtime_requirements().next().unwrap();
        assert_eq!(entry.requirement, expected);
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
        assert_eq!(vm.begin_parallel().is_ok(), expected == ParallelScheduler);
    }
}

#[test]
fn coverage_includes_layer_effects_and_the_verified_host_requests() {
    use RuntimeRequirement::*;

    for (body, origin, expected) in [
        (&b"\x42layer\0\x13\0"[..], "SCRIPT", LayerEffectHost),
        (
            &b"\x42layer\0\x14\0"[..],
            "SCRIPT",
            UnsupportedLayerEffect(20),
        ),
        (&b"\x43layer\0"[..], "SCRIPT", LayerEffectHost),
        (
            &b"\x1cGetMsgSkip\0\0\0\0\x01"[..],
            "SCRIPT",
            MessageSkipHost,
        ),
        (&b"\x1cGetMsgSkip\0\0\0\0\x02"[..], "SCRIPT", Unimplemented),
        (
            &b"\x1cDisableSC\0\0\x01\0\x01"[..],
            "SCRIPT",
            ShortcutRestrictionState,
        ),
        (&b"\x1cDisableSC\0\0\x02\0\x01"[..], "SCRIPT", Unimplemented),
        (&b"\x00"[..], "TITLE", TitlePreloadHost),
        (&b"\x00"[..], "SCRIPT", Unimplemented),
        (&b"\x1d\xff\xff"[..], "TITLE", TitleMessageWindowResetHost),
        (&b"\x1d\xff\xfe"[..], "TITLE", Unimplemented),
        (&b"\x1aopenTitle\0"[..], "MAINMENU", TitleMenuHost),
        (&b"\x1aopenTitle\0"[..], "TITLE", Unimplemented),
        (&b"\x1aopenOther\0"[..], "MAINMENU", Unimplemented),
    ] {
        let program = NativeProgram::decode(body, 1)
            .unwrap()
            .with_origin(origin.into());
        let entry = program.runtime_requirements().next().unwrap();
        assert_eq!(entry.requirement, expected, "{body:02x?}");
    }

    for (opcode, property, expected) in [
        (0x45, 6u8, LayerVectorHost),
        (0x45, 7, UnsupportedLayerProperty(7)),
        (0x46, 6, LayerVectorHost),
        (0x46, 7, LayerVectorHost),
        (0x46, 10, LayerVectorHost),
        (0x46, 11, LayerVectorHost),
        (0x46, 12, UnsupportedLayerProperty(12)),
    ] {
        let mut body = vec![opcode, 0, property];
        body.resize(if opcode == 0x45 { 20 } else { 21 }, 0);
        let program = NativeProgram::decode(&body, 1).unwrap();
        assert_eq!(
            program.runtime_requirements().next().unwrap().requirement,
            expected
        );
    }
}

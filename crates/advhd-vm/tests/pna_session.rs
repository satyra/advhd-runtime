use advhd_script::native_graphics::GraphicsLoadParameters;
use advhd_vm::*;
fn wide(b: &[u8]) -> Result<Vec<u16>, &'static str> {
    Ok(b.iter().map(|&b| b as u16).collect())
}
const LIMITS: StringLimits = StringLimits {
    max_expansions: 128,
    max_units: 32768,
};
const STATE: GraphicsHostState = GraphicsHostState {
    capture_object_present: true,
    notification_enabled: true,
};
#[derive(Default)]
struct Host {
    fail: bool,
    prepares: usize,
    deferred: Option<bool>,
}
impl GraphicsHost for Host {
    type Payload = Vec<i16>;
    type Error = &'static str;
    fn decode_layer_name(&mut self, b: &[u8]) -> Result<Vec<u16>, Self::Error> {
        wide(b)
    }
    fn resolve(&mut self, _: GraphicsLoadParameters<'_>) -> Result<ResolvedGraphic, Self::Error> {
        Err("unexpected resolve")
    }
    fn create_standard(
        &mut self,
        _: &GraphicIdentity,
        _: bool,
        _: u8,
    ) -> Result<Self::Payload, Self::Error> {
        Err("unexpected create")
    }
    fn has_mos(&mut self, _: &GraphicIdentity) -> Result<bool, Self::Error> {
        Err("unexpected query")
    }
    fn notify_mos(&mut self, _: bool) {
        panic!("unexpected notify")
    }
}
impl PnaAnimationHost for Host {
    fn prepare_pna_frames(
        &mut self,
        p: &mut Vec<i16>,
        frames: &[i16],
        deferred: bool,
    ) -> Result<u32, Self::Error> {
        if self.fail {
            return Err("prepare failed");
        }
        *p = frames.to_vec();
        self.prepares += 1;
        self.deferred = Some(deferred);
        Ok(0)
    }
}
fn scene(enabled: bool) -> SceneState<StandardGraphic<Vec<i16>>, ()> {
    scene_with_frames(enabled, 2)
}

fn scene_with_frames(enabled: bool, count: i16) -> SceneState<StandardGraphic<Vec<i16>>, ()> {
    let mut bank = PnaAnimationBank::default();
    for frame in 0..count {
        bank.register(
            vec![98],
            PnaKey {
                frame,
                fraction: f32::from(frame) / f32::from(count),
                flag: false,
            },
        )
        .unwrap();
    }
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
                    kind: GraphicKind::Pna,
                    pna: Some(bank),
                    identity: GraphicIdentity {
                        archive: vec![],
                        resource: vec![]
                    },
                    enabled,
                    option: 1,
                    association_mode: 0,
                    vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                    color: [1.0; 4],
                    effects: Vec::new(),
                    payload: vec![],
                    animations: Default::default(),
                }
            }
        )
        .is_ok());
    scene
}
fn playback(layer: u8, mode: u8, duration: f32) -> Vec<u8> {
    let mut b = vec![0x52, layer, 0, b'b', 0];
    b.extend(duration.to_le_bytes());
    b.extend([0; 6]);
    b.extend([mode, 0]);
    b
}

fn body(mode: u8) -> Vec<u8> {
    let mut b = playback(b'a', mode, 0.24);
    b.extend(b"\x37*\0");
    b
}
#[test]
fn fifteen_unique_frames_switch_to_native_deferred_preparation() {
    let bytes = body(2);
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    for (count, deferred) in [(14, false), (15, true), (31, true)] {
        let mut scene = scene_with_frames(true, count);
        let mut host = Host::default();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
        assert_eq!(host.deferred, Some(deferred));
        assert_eq!(
            scene.layer(&[97]).unwrap().payload.payload,
            (0..count).collect::<Vec<_>>()
        );
        assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
        assert_eq!(vm.advance_pna_animations(&mut scene, 224), 1);
        assert_eq!(
            scene
                .layer(&[97])
                .unwrap()
                .payload
                .pna
                .as_ref()
                .unwrap()
                .visible_frame(),
            Some(count - 1)
        );
        assert_eq!(vm.consume_pna_events(), 1);
        assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    }
}

#[test]
fn real_clock_completion_must_be_consumed_and_cannot_be_bypassed() {
    let bytes = body(2);
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene(true);
    let mut host = Host {
        fail: true,
        ..Default::default()
    };
    assert!(matches!(
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16),
        Err(PnaPlaybackError::Host(_))
    ));
    assert_eq!(vm.control().pc(), 0);
    assert_eq!(
        scene
            .layer(&[97])
            .unwrap()
            .payload
            .pna
            .as_ref()
            .unwrap()
            .track(&[98])
            .unwrap()
            .keys()
            .len(),
        2
    );
    host.fail = false;
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert_eq!(host.prepares, 1);
    assert_eq!(scene.layer(&[97]).unwrap().payload.payload, [0, 1]);
    assert_eq!(
        vm.run(10, |_| None, |_| {}).stop,
        RunStop::WaitingForPnaAnimation
    );
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, |_| None)
            .unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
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
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(
        vm.step_animation(&mut scene, wide, || Err("must not prepare"))
            .unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(
        vm.step_named_string(wide, LIMITS).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(
        vm.step_pna_key(&mut scene, wide, LIMITS).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    assert_eq!(vm.consume_pna_events(), 0);
    assert_eq!(vm.advance_pna_animations(&mut scene, 224), 1);
    assert_eq!(vm.advance_pna_animations(&mut scene, 1000), 0);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(vm.consume_pna_events(), 1);
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(scene.layer_order().is_empty());
}
#[test]
fn disabled_layer_does_not_advance_and_unsupported_mode_keeps_pc() {
    for mode in [1, 2, 3] {
        let bytes = body(mode);
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
        let mut scene = scene(false);
        let mut host = Host::default();
        let result = vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16);
        if mode == 3 {
            assert!(result.is_err());
            assert_eq!(vm.control().pc(), 0);
            assert_eq!(host.prepares, 0);
        } else {
            result.unwrap();
            assert_eq!(vm.advance_pna_animations(&mut scene, 1000), 0);
            assert_eq!(vm.consume_pna_events(), 0);
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForPnaAnimation
            );
        }
    }
}

#[test]
fn pna_modes_distinguish_input_events_from_clock_completion() {
    for (mode, accepts_input) in [(1, false), (2, true)] {
        let mut bytes = playback(b'a', mode, f32::from_bits(0x3e2e147b));
        let next_pc = bytes.len();
        bytes.extend(b"\x37*\0");
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
        let mut scene = scene(true);
        let mut host = Host::default();
        assert_eq!(
            vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
                .unwrap(),
            ScriptStepOutcome::AnimationDispatched {
                from: 0,
                to: next_pc,
                batch_end: true,
            },
        );
        assert_eq!(host.prepares, 1);
        assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
        assert!(!vm.dispatch_pna_input_event(1));
        assert_eq!(vm.dispatch_pna_input_event(0), accepts_input);
        assert!(!vm.dispatch_pna_input_event(0));
        if !accepts_input {
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForPnaAnimation
            );
        }
        assert_eq!(vm.advance_pna_animations(&mut scene, 153), 0);
        assert_eq!(vm.advance_pna_animations(&mut scene, 1), 1);
        assert_eq!(vm.consume_pna_events(), 1);
        assert!(!vm.dispatch_pna_input_event(0));
        vm.step_with_scene(&mut scene, |_| None).unwrap();
        assert!(scene.layer_order().is_empty());
    }
}

#[test]
fn previous_track_completion_does_not_release_another_track_wait() {
    let mut bytes = playback(b'a', 2, 0.24);
    bytes.extend(playback(b'c', 1, 0.24));
    bytes.extend(b"\x37*\0");
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene = scene(true);
    assert!(scene
        .insert_layer(vec![u16::from(b'c')], scene.layer(&[97]).unwrap().clone())
        .is_ok());
    let mut host = Host::default();
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    assert!(vm.dispatch_pna_input_event(0));
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    assert_eq!(vm.advance_pna_animations(&mut scene, 208), 1);
    assert_eq!(vm.consume_pna_events(), 1);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 1);
    assert_eq!(vm.consume_pna_events(), 1);
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(scene.layer_order().is_empty());
}

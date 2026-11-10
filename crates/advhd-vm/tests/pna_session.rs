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
    fn prepare_pna_frames(&mut self, p: &mut Vec<i16>, frames: &[i16]) -> Result<u32, Self::Error> {
        if self.fail {
            return Err("prepare failed");
        }
        *p = frames.to_vec();
        self.prepares += 1;
        Ok(0)
    }
}
fn scene(enabled: bool) -> SceneState<StandardGraphic<Vec<i16>>, ()> {
    let mut bank = PnaAnimationBank::default();
    bank.register(
        vec![98],
        PnaKey {
            frame: 0,
            fraction: 0.0,
            flag: false,
        },
    )
    .unwrap();
    bank.register(
        vec![98],
        PnaKey {
            frame: 1,
            fraction: 0.5,
            flag: false,
        },
    )
    .unwrap();
    let mut scene = SceneState::default();
    assert!(scene
        .insert_layer(
            vec![97],
            SceneLayer {
                associated_name: vec![],
                payload: StandardGraphic {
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
                    payload: vec![],
                    animations: Default::default(),
                }
            }
        )
        .is_ok());
    scene
}
fn body(mode: u8) -> Vec<u8> {
    let mut b = b"\x52a\0b\0".to_vec();
    b.extend(0.24f32.to_le_bytes());
    b.extend([0; 6]);
    b.extend([mode, 0]);
    b.extend(b"\x37*\0");
    b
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
    for mode in [1, 2] {
        let bytes = body(mode);
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
        let mut scene = scene(false);
        let mut host = Host::default();
        let result = vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16);
        if mode == 1 {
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

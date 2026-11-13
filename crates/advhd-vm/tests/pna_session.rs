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
    fn resolve(&mut self, _: &[u16], _: &[u16]) -> Result<ResolvedGraphic, Self::Error> {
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
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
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

fn callback_playback(layer: u8, mode: u8, target: &[u8]) -> Vec<u8> {
    let mut bytes = playback(layer, mode, 0.24);
    bytes.pop();
    bytes.extend(target);
    bytes.push(0);
    bytes
}

#[test]
fn nonempty_callbacks_register_asynchronously_for_all_four_modes() {
    for mode in 0..=3 {
        let bytes = callback_playback(b'a', mode, b"AUTOREMOVE");
        let program = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        let mut scene = scene(true);
        let mut host = Host::default();
        assert_eq!(
            vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
                .unwrap(),
            ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: 0,
                to: bytes.len(),
                opcode: 0x52
            })
        );
        assert!(!vm.dispatch_pna_input_event(0));
        assert!(vm.pending_pna_callback().is_none());
        assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
        assert_eq!(vm.advance_pna_animations(&mut scene, 224), 1);
        assert_eq!(vm.consume_pna_events(), 1);
        let expected = wide(b"AUTOREMOVE").unwrap();
        assert_eq!(
            vm.pending_pna_callback(),
            Some((expected.as_slice(), &[97][..], &[98][..]))
        );
        // Event consumption never executes or drops a ready callback.
        assert_eq!(vm.consume_pna_events(), 0);
        assert!(scene.layer(&[97]).is_some());
        assert_eq!(vm.pending_pna_callback().unwrap().0, expected);
        assert!(vm.dispatch_ready_pna_autoremove(&mut scene).unwrap());
        assert!(scene.layer(&[97]).is_none());
        assert!(!vm.has_pna_callbacks());
        assert!(!vm.dispatch_ready_pna_autoremove(&mut scene).unwrap());
    }
}

#[test]
fn callback_target_uses_resource_expansion_before_registration() {
    let mut bytes = b"\x6e@target\0callback\0".to_vec();
    bytes.extend(callback_playback(b'a', 3, b"@target"));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    vm.step_named_string(wide, LIMITS).unwrap();
    let mut scene = scene(true);
    vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
        .unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    assert_eq!(
        vm.pending_pna_callback().unwrap().0,
        wide(b"CALLBACK").unwrap()
    );
}

#[derive(Clone)]
struct CallbackSnapshot<'p, 'b> {
    _vm: NativeScriptVm<'p, 'b>,
    _text: TextSubmission,
}
#[derive(Default)]
struct CallbackTextHost {
    finishes: usize,
}
impl TextAdvanceHost for CallbackTextHost {
    type Error = ();
    fn finish_unvoiced_page(&mut self) -> Result<(), ()> {
        self.finishes += 1;
        Ok(())
    }
}
impl<'p, 'b: 'p> TextHost<'p, 'b> for CallbackTextHost {
    type Error = ();
    type Checkpoint = Option<std::rc::Rc<CallbackSnapshot<'p, 'b>>>;
    fn decode_text(&self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
        Ok(bytes.iter().map(|b| u16::from(*b)).collect())
    }
    fn use_name_window(&self) -> bool {
        false
    }
    fn prepare_unvoiced_text(
        &self,
        submission: &TextSubmission,
    ) -> Result<TextHistoryContext<Self::Checkpoint>, ()> {
        let _ = submission;
        Ok(TextHistoryContext {
            mode: 0,
            source_checkpoint: None,
            metadata_index: 0,
        })
    }
    fn submit_and_capture(
        &mut self,
        vm: &NativeScriptVm<'p, 'b>,
        text: &TextState<Self::Checkpoint>,
    ) -> Result<Self::Checkpoint, ()> {
        Ok(Some(std::rc::Rc::new(CallbackSnapshot {
            _vm: vm.clone(),
            _text: text.current.clone().unwrap(),
        })))
    }
    fn complete_empty_page(&mut self, _: bool) -> Result<(), ()> {
        Ok(())
    }
}

fn callback_text(text: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x14, 0, 0, 0, 0, 0];
    bytes.extend(text);
    bytes.extend([0, 0]);
    bytes
}

#[test]
fn callback_return_continues_caller_in_same_batch_without_consuming_old_text_wait() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(callback_text(b"Original%K%P"));
    let caller_marker = bytes.len();
    bytes.extend(b"\x0b\x00\x00\x01");
    let root = NativeProgram::decode(&bytes, 10).unwrap();
    let callback = NativeProgram::decode(b"\x04INNER\0\x05", 4).unwrap();
    let inner = NativeProgram::decode(b"\x0b\x01\x00\x01\x05", 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false; 2], 0).unwrap(), 3);
    let mut scene = scene(true);
    let mut graphics = Host::default();
    let mut host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    vm.step_pna_playback(&mut scene, &mut graphics, LIMITS, 16)
        .unwrap();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let old = vm.pending_text().unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    assert_eq!(
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap(),
        PnaCallbackDispatch::Called {
            from: caller_marker,
            return_pc: caller_marker
        }
    );
    assert!(vm.pending_text().is_none());
    assert!(vm.callback_active_context());
    vm.step(|name| (name == b"INNER").then_some(&inner))
        .unwrap();
    vm.step(|_| None).unwrap();
    vm.step(|_| None).unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().pc(), caller_marker);
    assert!(vm.callback_batch_active());
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), [true, true]);
    vm.finish_callback_batch();
    assert!(!vm.callback_active_context());
    assert_eq!(vm.pending_text(), Some(old));
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(old)
    );
    assert_eq!(
        text.current.as_ref().unwrap().markup.text,
        wide(b"Original").unwrap()
    );
    assert_eq!(
        vm.advance_text(old, &mut host).unwrap(),
        TextAdvance::Resumed { pc: bytes.len() }
    );
}

#[test]
fn callback_text_adds_wait_and_two_distinct_inputs_consume_oldest_first() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(callback_text(b"Original%K%P"));
    bytes.extend(b"\x0b\x00\x00\x01");
    let root = NativeProgram::decode(&bytes, 10).unwrap();
    let mut child_bytes = callback_text(b"Callback%K%P");
    child_bytes.push(5);
    let child = NativeProgram::decode(&child_bytes, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 3);
    let mut scene = scene(true);
    let mut graphics = Host::default();
    let mut host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    text.read_lines.insert(vec![67], ReadLines::new(1));
    vm.step_pna_playback(&mut scene, &mut graphics, LIMITS, 16)
        .unwrap();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let old = vm.pending_text().unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    assert_eq!(
        vm.dispatch_ready_pna_callback(|_| None),
        Err(SessionError::MissingTarget { pc: old.next_pc })
    );
    assert!(vm.pending_pna_callback().is_some());
    assert_eq!(vm.depth(), 0);
    assert_eq!(vm.pending_text(), Some(old));
    vm.dispatch_ready_pna_callback(|_| Some(&child)).unwrap();
    assert_eq!(
        vm.active_instruction().unwrap().unwrap().operands,
        &child_bytes[1..child_bytes.len() - 1]
    );
    vm.step_text(&mut text, &mut host, &[67]).unwrap();
    let displayed = vm.pending_text().unwrap();
    assert!(!vm.callback_batch_active());
    assert!(vm.has_nested_text_waits());
    assert_eq!(
        vm.advance_text(old, &mut host).unwrap(),
        TextAdvance::Ignored
    );
    let mut saved = vm.clone();
    let TextAdvance::StillWaiting { wait: rearmed } =
        vm.advance_text(displayed, &mut host).unwrap()
    else {
        panic!("first input must consume the old registration")
    };
    assert_ne!(rearmed.id, displayed.id);
    assert!(!vm.has_nested_text_waits());
    assert_eq!(host.finishes, 1);
    assert_eq!(
        vm.advance_text(displayed, &mut host).unwrap(),
        TextAdvance::Ignored
    );
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(rearmed)
    );
    assert!(matches!(
        saved.advance_text(displayed, &mut host).unwrap(),
        TextAdvance::StillWaiting { .. }
    ));
    assert_eq!(vm.pending_text(), Some(rearmed));
    assert_eq!(
        text.current.as_ref().unwrap().markup.text,
        wide(b"Callback").unwrap()
    );
    assert_eq!(
        vm.advance_text(rearmed, &mut host).unwrap(),
        TextAdvance::Resumed {
            pc: child_bytes.len() - 1
        }
    );
    vm.step(|_| None).unwrap();
    assert!(!vm.callback_active_context());
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), [true]);
    assert!(vm.pending_text().is_none());
}

#[test]
fn callback_first_batch_rejects_unverified_open_window_before_vm_changes() {
    let bytes = callback_playback(b'a', 0, b"CB");
    let root = NativeProgram::decode(&bytes, 4).unwrap();
    let callback = NativeProgram::decode(&[0x16, 1, 0], 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = scene(true);
    vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
        .unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    assert!(matches!(
        vm.step(|_| None),
        Err(SessionError::UnsupportedCallbackInstruction {
            pc: 0,
            opcode: 0x16
        })
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(vm.timers().iter().next().is_none());
    assert!(vm.callback_batch_active());
}

#[test]
fn resolved_empty_callback_uses_blocking_mode_and_rejects_empty_mode_three_before_preparation() {
    for mode in [2, 3] {
        let mut bytes = b"\x6e@target\0\0".to_vec();
        let from = bytes.len();
        bytes.extend(callback_playback(b'a', mode, b"@target"));
        let program = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        vm.step_named_string(wide, LIMITS).unwrap();
        let mut scene = scene(true);
        let mut host = Host::default();
        let result = vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16);
        if mode == 2 {
            assert_eq!(
                result.unwrap(),
                ScriptStepOutcome::AnimationDispatched {
                    from,
                    to: bytes.len(),
                    batch_end: true,
                }
            );
            assert_eq!(host.prepares, 1);
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForPnaAnimation
            );
            assert!(vm.dispatch_pna_input_event(0));
        } else {
            assert!(matches!(
                result,
                Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters))
            ));
            assert_eq!(host.prepares, 0);
            assert_eq!(vm.control().pc(), from);
            assert!(!scene
                .layer(&[97])
                .unwrap()
                .payload
                .pna
                .as_ref()
                .unwrap()
                .is_running());
        }
        assert!(!vm.has_pna_callbacks());
    }
}

const TIMER_SETTINGS: TimerSettings = TimerSettings {
    speed: 0,
    fast: false,
};
fn timer_create(name: u8, seconds: f32) -> Vec<u8> {
    let mut bytes = vec![0x11, name, 0, 0];
    bytes.extend(seconds.to_le_bytes());
    bytes
}
fn timer_wait(name: u8) -> Vec<u8> {
    vec![0x12, name, 0, 0, 0]
}
fn make_callback_ready(
    vm: &mut NativeScriptVm<'_, '_>,
    scene: &mut SceneState<StandardGraphic<Vec<i16>>, ()>,
) {
    vm.advance_pna_animations(scene, 16);
    vm.advance_pna_animations(scene, 224);
    vm.consume_pna_events();
}

#[test]
fn callback_bypasses_old_timer_until_batch_boundary_and_clocks_keep_running() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(timer_create(b't', 1.0));
    bytes.extend(timer_wait(b't'));
    let marker = bytes.len();
    bytes.extend(b"\x0b\x00\x00\x01");
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let callback = NativeProgram::decode(&[0x05], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 2);
    let mut scene = scene(true);
    vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
        .unwrap();
    for _ in 0..2 {
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    }
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    assert!(vm.has_pending_timer_wait());
    assert!(!vm.timer_wait_blocks_dispatch());
    // Checkpoint during the bypass must retain both batch state and live clock.
    let mut saved = vm.clone();
    assert_eq!(vm.advance_timers(500), 0);
    vm.step(|_| None).unwrap();
    assert_eq!(vm.location().pc, marker);
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), [true]);
    vm.finish_callback_batch();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.advance_timers(500), 1);
    vm.consume_timer_events();
    assert!(!vm.timer_wait_blocks_dispatch());
    // A completion while still in the callback's first batch removes the wait.
    assert_eq!(saved.advance_timers(1000), 1);
    saved.consume_timer_events();
    saved.finish_callback_batch();
    assert!(!saved.has_pending_timer_wait());
    saved.step(|_| None).unwrap();
    assert_eq!(saved.location().pc, marker);
}

#[test]
fn callback_new_timer_yields_until_old_and_new_completions_in_either_order() {
    for old_first in [false, true] {
        let mut bytes = callback_playback(b'a', 0, b"CB");
        bytes.extend(timer_create(b'o', if old_first { 1.0 } else { 2.0 }));
        bytes.extend(timer_wait(b'o'));
        let marker = bytes.len();
        bytes.extend(b"\x0b\x00\x00\x01");
        let root = NativeProgram::decode(&bytes, 8).unwrap();
        let mut cb = timer_create(b'n', if old_first { 2.0 } else { 1.0 });
        cb.extend(timer_wait(b'n'));
        cb.push(5);
        let callback = NativeProgram::decode(&cb, 8).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 2);
        let mut scene = scene(true);
        vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
            .unwrap();
        for _ in 0..2 {
            vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        }
        make_callback_ready(&mut vm, &mut scene);
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        assert!(vm.callback_batch_active());
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        assert!(!vm.callback_batch_active());
        assert_eq!(vm.depth(), 1);
        let callback_pc = vm.location().pc;
        let mut saved = vm.clone();
        assert_eq!(vm.advance_timers(1000), 1);
        vm.consume_timer_events();
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForTimer
        );
        assert_eq!(vm.location().pc, callback_pc);
        assert_eq!(vm.advance_timers(1000), 1);
        vm.consume_timer_events();
        vm.step(|_| None).unwrap();
        assert_eq!((vm.depth(), vm.location().pc), (0, marker));
        // The checkpoint owns an independent full set of live waits and clocks.
        assert_eq!(saved.advance_timers(2000), 2);
        assert_eq!(saved.consume_timer_events(), 2);
        saved.step(|_| None).unwrap();
        assert_eq!(saved.location().pc, marker);
    }
}

#[test]
fn callback_same_name_timer_completions_consume_one_registration_each() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(timer_create(b't', 0.0));
    bytes.extend(timer_create(b't', 1.0));
    bytes.extend(timer_wait(b't'));
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let mut cb = timer_wait(b't');
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = scene(true);
    vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
        .unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    assert_eq!(vm.advance_timers(0), 1); // Queue first completion before recreating name.
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    assert_eq!(vm.consume_timer_events(), 1);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.advance_timers(1000), 1);
    vm.consume_timer_events();
    vm.step(|_| None).unwrap();
    assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
}

fn callback_wait_scene() -> SceneState<StandardGraphic<Vec<i16>>, ()> {
    let mut result = scene(true);
    for name in *b"cd" {
        let layer = result.layer(&[97]).unwrap().clone();
        assert!(result.insert_layer(vec![u16::from(name)], layer).is_ok());
    }
    result
}

#[test]
fn callback_bypasses_old_pna_wait_through_return_until_the_next_batch() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(playback(b'c', 1, 1.0));
    let marker = bytes.len();
    bytes.extend(b"\x0b\x00\x00\x01");
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let callback = NativeProgram::decode(&[5], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 2);
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    for _ in 0..2 {
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
    }
    assert!(vm.pna_wait_blocks_dispatch());
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    assert!(vm.has_pending_pna_wait());
    assert!(!vm.pna_wait_blocks_dispatch());
    let mut saved = vm.clone();
    let mut saved_scene = scene.clone();
    vm.step(|_| None).unwrap();
    assert_eq!(vm.location().pc, marker);
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), [true]);
    vm.finish_callback_batch();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    vm.advance_pna_animations(&mut scene, 1000);
    vm.consume_pna_events();
    assert!(!vm.has_pending_pna_wait());
    // A checkpoint during the bypass retains both the wait and active clock.
    saved.advance_pna_animations(&mut saved_scene, 1000);
    saved.consume_pna_events();
    saved.finish_callback_batch();
    saved.step(|_| None).unwrap();
    assert_eq!(saved.location().pc, marker);
}

#[test]
fn callback_mode_one_pna_yields_until_both_old_and_new_tracks_complete() {
    for old_first in [false, true] {
        let mut bytes = callback_playback(b'a', 0, b"CB");
        bytes.extend(playback(b'c', 1, 1.0));
        let root = NativeProgram::decode(&bytes, 8).unwrap();
        let mut cb = playback(b'd', 1, if old_first { 2.0 } else { 0.5 });
        let return_pc = cb.len();
        cb.push(5);
        let callback = NativeProgram::decode(&cb, 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
        let mut scene = callback_wait_scene();
        let mut host = Host::default();
        for _ in 0..2 {
            vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
                .unwrap();
        }
        make_callback_ready(&mut vm, &mut scene);
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
        assert!(!vm.callback_batch_active());
        assert!(vm.pna_wait_blocks_dispatch());
        let mut checkpoint = vm.clone();
        let mut checkpoint_scene = scene.clone();
        // First tick is capped independently for the newly started PNA track.
        vm.advance_pna_animations(&mut scene, 16);
        vm.advance_pna_animations(&mut scene, if old_first { 1000 } else { 500 });
        assert_eq!(vm.consume_pna_events(), 1);
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForPnaAnimation
        );
        assert_eq!((vm.depth(), vm.location().pc), (1, return_pc));
        vm.advance_pna_animations(&mut scene, 2000);
        assert_eq!(vm.consume_pna_events(), 1);
        vm.step(|_| None).unwrap();
        assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
        checkpoint.advance_pna_animations(&mut checkpoint_scene, 16);
        checkpoint.advance_pna_animations(&mut checkpoint_scene, 2000);
        assert_eq!(checkpoint.consume_pna_events(), 2);
        checkpoint.step(|_| None).unwrap();
        assert_eq!(
            (checkpoint.depth(), checkpoint.location().pc),
            (0, bytes.len())
        );
    }
}

#[test]
fn callback_new_pna_yield_restores_old_text_before_returning() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(callback_text(b"Original%K%P"));
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let mut cb = playback(b'c', 1, 1.0);
    let return_pc = cb.len();
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    let mut text_host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    vm.step_text(&mut text, &mut text_host, &[83]).unwrap();
    let old = vm.pending_text().unwrap();
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert_eq!(vm.pending_text(), Some(old));
    assert!(!vm.callback_batch_active());
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 1000);
    vm.consume_pna_events();
    assert!(!vm.has_pending_pna_wait());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(old)
    );
    assert_eq!((vm.depth(), vm.location().pc), (1, return_pc));
    vm.advance_text(old, &mut text_host).unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
}

#[test]
fn callback_pna_unverified_modes_reject_before_resource_preparation() {
    for (mode, target) in [(0, b"".as_slice()), (2, b""), (3, b"CB")] {
        let bytes = callback_playback(b'a', 0, b"CB");
        let root = NativeProgram::decode(&bytes, 2).unwrap();
        let cb = callback_playback(b'c', mode, target);
        let callback = NativeProgram::decode(&cb, 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
        let mut scene = callback_wait_scene();
        let mut host = Host::default();
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
        make_callback_ready(&mut vm, &mut scene);
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
        let prepares = host.prepares;
        assert!(matches!(
            vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16),
            Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters))
        ));
        assert_eq!(host.prepares, prepares);
        assert_eq!(vm.location().pc, 0);
        assert!(!vm.has_pending_pna_wait());
    }
}

#[test]
fn callback_new_text_waits_for_old_pna_completion_and_input() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(playback(b'c', 1, 1.0));
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let mut cb = callback_text(b"Callback%K%P");
    let return_pc = cb.len();
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    for _ in 0..2 {
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
    }
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    let mut text_host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![67], ReadLines::new(1));
    vm.step_text(&mut text, &mut text_host, &[67]).unwrap();
    let wait = vm.pending_text().unwrap();
    assert!(!vm.callback_batch_active());
    assert!(vm.has_pending_pna_wait());
    vm.advance_pna_animations(&mut scene, 1000);
    vm.consume_pna_events();
    assert!(!vm.has_pending_pna_wait());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(wait)
    );
    assert_eq!((vm.depth(), vm.location().pc), (1, return_pc));
    vm.advance_text(wait, &mut text_host).unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
}

#[test]
fn callback_rejects_old_mode_two_pna_wait_without_consuming_ready_registration() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(playback(b'c', 2, 1.0));
    let root = NativeProgram::decode(&bytes, 4).unwrap();
    let callback = NativeProgram::decode(&[5], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = callback_wait_scene();
    for _ in 0..2 {
        vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
            .unwrap();
    }
    make_callback_ready(&mut vm, &mut scene);
    assert!(
        matches!(vm.dispatch_ready_pna_callback(|_| Some(&callback)),
        Err(SessionError::UnsupportedCallbackContext { pc }) if pc == bytes.len())
    );
    assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
    assert!(vm.pending_pna_callback().is_some());
    assert!(vm.pna_wait_blocks_dispatch());
    assert!(!vm.callback_batch_active());
}

#[test]
fn callback_pna_parameter_guard_remains_after_a_wait_yield() {
    let bytes = callback_playback(b'a', 0, b"CB");
    let root = NativeProgram::decode(&bytes, 4).unwrap();
    let mut cb = playback(b'c', 1, 0.5);
    let unsupported_pc = cb.len();
    cb.extend(playback(b'd', 2, 1.0));
    let callback = NativeProgram::decode(&cb, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert!(!vm.callback_batch_active());
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 1000);
    vm.consume_pna_events();
    let prepares = host.prepares;
    assert!(matches!(
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16),
        Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters))
    ));
    assert_eq!(host.prepares, prepares);
    assert_eq!(vm.location().pc, unsupported_pc);
}
#[test]
fn opaque_pna_input_releases_wait_without_stopping_clock_and_survives_clone() {
    let bytes = playback(b'a', 2, 0.24);
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    vm.set_pna_input_enabled(true);
    let mut scene = scene(true);
    vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
        .unwrap();
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    let token = vm.pending_animation_input().unwrap();
    assert_eq!(token, 1u64 << 61);
    let mut saved = vm.clone();
    let mut saved_scene = scene.clone();
    for (timeline, scene) in [(&mut vm, &mut scene), (&mut saved, &mut saved_scene)] {
        let frame = scene
            .layer(&[97])
            .unwrap()
            .payload
            .pna
            .as_ref()
            .unwrap()
            .visible_frame();
        assert!(timeline.interrupt_animation_waits(scene, token).unwrap());
        assert_eq!(
            scene
                .layer(&[97])
                .unwrap()
                .payload
                .pna
                .as_ref()
                .unwrap()
                .visible_frame(),
            frame
        );
        assert!(!timeline.has_pending_pna_wait());
        assert_eq!(timeline.pending_animation_input(), None);
        assert_eq!(timeline.animation_input_generation(), 1);
        assert!(!timeline.interrupt_animation_waits(scene, token).unwrap());
        let mut selected_clone = timeline.clone();
        let mut selected_scene = scene.clone();
        assert_eq!(timeline.advance_pna_animations(scene, 224), 1);
        assert_eq!(
            selected_clone.advance_pna_animations(&mut selected_scene, 224),
            1
        );
        assert_eq!(timeline.consume_pna_events(), 1);
        assert_eq!(selected_clone.consume_pna_events(), 1);
        assert_eq!(
            scene
                .layer(&[97])
                .unwrap()
                .payload
                .pna
                .as_ref()
                .unwrap()
                .visible_frame(),
            Some(1)
        );
        assert_eq!(
            selected_scene
                .layer(&[97])
                .unwrap()
                .payload
                .pna
                .as_ref()
                .unwrap()
                .visible_frame(),
            Some(1)
        );
        assert!(!timeline.has_pending_pna_wait());
        assert!(!selected_clone.has_pending_pna_wait());
    }
}

#[test]
fn callback_mode_two_pna_input_skips_old_mode_one_and_clone_keeps_both_waits() {
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(playback(b'c', 1, 1.0));
    let root = NativeProgram::decode(&bytes, 8).unwrap();
    let mut cb = playback(b'd', 2, 2.0);
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
    vm.set_pna_input_enabled(true);
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    for _ in 0..2 {
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
    }
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    assert!(!vm.callback_batch_active());
    let mut saved = vm.clone();
    let mut saved_scene = scene.clone();
    let token = vm.pending_animation_input().unwrap();
    assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
    assert!(vm.has_pending_pna_wait());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForPnaAnimation
    );
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 1000);
    assert_eq!(vm.consume_pna_events(), 1);
    vm.step(|_| None).unwrap();
    assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
    // Type0 input releases only the selected type10 wait registration. It never stops new's clock.
    assert!(vm.advance_pna_animations(&mut scene, 1000) > 0);
    assert_eq!(vm.consume_pna_events(), 1);
    assert!(!vm.has_pending_pna_wait());
    saved.advance_pna_animations(&mut saved_scene, 16);
    saved.advance_pna_animations(&mut saved_scene, 1000);
    assert_eq!(saved.consume_pna_events(), 1);
    assert!(saved.has_pending_pna_wait());
    saved.advance_pna_animations(&mut saved_scene, 1000);
    assert_eq!(saved.consume_pna_events(), 1);
    saved.step(|_| None).unwrap();
    assert_eq!((saved.depth(), saved.location().pc), (0, bytes.len()));
}

#[test]
fn callback_mode_two_pna_preserves_old_text_input_order() {
    for natural in [false, true] {
        let mut bytes = callback_playback(b'a', 0, b"CB");
        bytes.extend(callback_text(b"Original%K%P"));
        let root = NativeProgram::decode(&bytes, 8).unwrap();
        let mut cb = playback(b'c', 2, 1.0);
        cb.push(5);
        let callback = NativeProgram::decode(&cb, 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 0).unwrap(), 2);
        vm.set_pna_input_enabled(true);
        let mut scene = callback_wait_scene();
        let mut host = Host::default();
        let mut text_host = CallbackTextHost::default();
        let mut text = TextState::default();
        text.read_lines.insert(vec![83], ReadLines::new(1));
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
        vm.step_text(&mut text, &mut text_host, &[83]).unwrap();
        let old = vm.pending_text().unwrap();
        make_callback_ready(&mut vm, &mut scene);
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
        assert_eq!(vm.pending_text(), Some(old));
        if natural {
            vm.advance_pna_animations(&mut scene, 16);
            vm.advance_pna_animations(&mut scene, 1000);
            vm.consume_pna_events();
            assert!(!vm.has_pending_pna_wait());
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForText(old)
            );
        }
        assert!(matches!(
            vm.advance_text_with_animations(&mut scene, old, &mut text_host)
                .unwrap(),
            TextAdvance::Resumed { .. }
        ));
        assert!(vm.pending_text().is_none());
        if !natural {
            assert!(
                vm.has_pending_pna_wait(),
                "older text alone consumes the first gesture"
            );
            let token = vm.pending_animation_input().unwrap();
            assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
            assert!(!vm.has_pending_pna_wait());
        }
        vm.step(|_| None).unwrap();
        assert_eq!((vm.depth(), vm.location().pc), (0, bytes.len()));
    }
}

struct ParallelNoTransition;
impl TransitionCompletionHost for ParallelNoTransition {
    fn clear_transition_capture(&mut self) {
        panic!("unexpected transition")
    }
    fn has_mos(&mut self) -> bool {
        false
    }
    fn notify_mos(&mut self, _: bool) {
        panic!("unexpected transition")
    }
    fn reset_special_layers(&mut self) {
        panic!("unexpected transition")
    }
}
impl TransitionHost for ParallelNoTransition {
    type Error = ();
    fn prepare_transition_resources(&mut self) -> Result<(), ()> {
        panic!("unexpected transition")
    }
    fn capture_present(&self) -> bool {
        false
    }
    fn effect_available(&self, _: u16) -> bool {
        false
    }
    fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
        panic!("unexpected transition")
    }
    fn clear_captured_layer(&mut self) {
        panic!("unexpected transition")
    }
}

#[test]
fn parallel_child_callback_timer_yields_without_consuming_root_text_or_old_child_timer() {
    // Original round109-e6-callback-waits-oracle: the callback gets context1,
    // and its short new timer cannot release an older child timer registration.
    let mut bytes = vec![0xe6; 9];
    bytes.extend(callback_playback(b'a', 0, b"CB"));
    bytes.extend(timer_create(b't', 4.0));
    bytes.extend(timer_wait(b't'));
    let split = bytes.len();
    bytes.extend([0x0b, 0, 0, 1]);
    let end = bytes.len();
    bytes[1..5].copy_from_slice(&(split as u32).to_le_bytes());
    bytes[5..9].copy_from_slice(&(end as u32).to_le_bytes());
    bytes.extend(callback_text(b"Root%K%P"));
    bytes.push(0xff);
    let root = NativeProgram::decode(&bytes, 20).unwrap();
    let mut cb = timer_create(b'c', 0.3);
    cb.extend(timer_wait(b'c'));
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 3);
    let mut scene = scene(true);
    let mut graphics = Host::default();
    let mut host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let settings = TimerSettings {
        speed: 0,
        fast: false,
    };
    let mut transition = ParallelNoTransition;
    vm.begin_parallel().unwrap();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let old_root = vm.pending_text().unwrap();
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.step_pna_playback(&mut scene, &mut graphics, LIMITS, 16)
        .unwrap();
    vm.step_timer(wide, settings).unwrap();
    vm.step_timer(wide, settings).unwrap();
    vm.observe_parallel_batch().unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    assert!(vm.dispatch_ready_pna_callback(|_| Some(&callback)).is_err());
    assert!(vm.pending_pna_callback().is_some());
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert!(vm.parallel_child_dispatch_active());
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_timer(wide, settings).unwrap();
    vm.step_timer(wide, settings).unwrap();
    assert_eq!(vm.depth(), 1);
    vm.observe_parallel_batch().unwrap();
    let mut cancelled = vm.clone();
    cancelled
        .advance_parallel_root_text(old_root, &mut host)
        .unwrap();
    let callback_pc = cancelled.control().pc();
    assert!(matches!(
        cancelled.dispatch_parallel_batch(&mut transition),
        Err(advhd_vm::parallel::ParallelExecutionError::InvalidInstruction(_))
    ));
    assert_eq!(cancelled.control().pc(), callback_pc);
    assert_eq!(cancelled.depth(), 1);
    assert!(cancelled.has_pending_timer_wait());
    assert!(!cancelled.parallel_child_dispatch_active());
    vm.advance_timers(300);
    vm.consume_timer_events();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert_eq!(vm.depth(), 1);
    vm.observe_parallel_batch().unwrap();
    vm.advance_timers(3700);
    vm.consume_timer_events();
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert!(matches!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::Returned { .. }
    ));
    vm.step(|_| None).unwrap();
    assert!(vm.parallel_child_at_bound());
    vm.finish_callback_batch();
    vm.observe_parallel_batch().unwrap();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.observe_parallel_batch().unwrap();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert!(!vm.parallel_active());
    assert_eq!(vm.pending_text(), Some(old_root));
    assert_eq!(vm.control().flags(), [true]);
    assert_eq!(text.current.unwrap().markup.text, wide(b"Root").unwrap());
}

#[test]
fn parallel_child_callback_text_retains_root_wait_and_reblocks_on_old_child_timer() {
    let mut bytes = vec![0xe6; 9];
    bytes.extend(callback_playback(b'a', 0, b"CB"));
    bytes.extend(timer_create(b't', 4.0));
    bytes.extend(timer_wait(b't'));
    let split = bytes.len();
    bytes.extend([0x0b, 0, 0, 1]);
    let end = bytes.len();
    bytes[1..5].copy_from_slice(&(split as u32).to_le_bytes());
    bytes[5..9].copy_from_slice(&(end as u32).to_le_bytes());
    bytes.extend(callback_text(b"Root%K%P"));
    bytes.push(0xff);
    let root = NativeProgram::decode(&bytes, 20).unwrap();
    let mut cb = callback_text(b"Callback%K%P");
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 3);
    let mut scene = scene(true);
    let mut graphics = Host::default();
    let mut host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let settings = TimerSettings {
        speed: 0,
        fast: false,
    };
    let mut transition = ParallelNoTransition;
    vm.begin_parallel().unwrap();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let old_root = vm.pending_text().unwrap();
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.step_pna_playback(&mut scene, &mut graphics, LIMITS, 16)
        .unwrap();
    vm.step_timer(wide, settings).unwrap();
    vm.step_timer(wide, settings).unwrap();
    vm.observe_parallel_batch().unwrap();
    vm.advance_pna_animations(&mut scene, 16);
    vm.advance_pna_animations(&mut scene, 224);
    vm.consume_pna_events();
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let callback_wait = vm.pending_text().unwrap();
    assert_ne!(callback_wait, old_root);
    vm.observe_parallel_batch().unwrap();
    vm.advance_text(callback_wait, &mut host).unwrap();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert_eq!(vm.depth(), 1);
    vm.observe_parallel_batch().unwrap();
    vm.advance_timers(4000);
    vm.consume_timer_events();
    assert!(vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.step(|_| None).unwrap();
    vm.step(|_| None).unwrap();
    vm.finish_callback_batch();
    vm.observe_parallel_batch().unwrap();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    vm.observe_parallel_batch().unwrap();
    assert!(!vm.dispatch_parallel_batch(&mut transition).unwrap());
    assert_eq!(vm.pending_text(), Some(old_root));
    // Native return restores the cursor, never the old text object.
    assert_eq!(
        text.current.unwrap().markup.text,
        wide(b"Callback").unwrap()
    );
}

fn exercise_callback_created_parallel(tail_text: bool, root_text: bool, nested_child: bool) {
    // round110-e6-inside-callback-lifecycle-oracle: context0 callback retains
    // its caller frame while a new independent context1 cursor drains E6.
    let mut bytes = callback_playback(b'a', 0, b"CB");
    bytes.extend(timer_create(b'o', 4.0));
    bytes.extend(timer_wait(b'o'));
    bytes.push(0xff);
    let root = NativeProgram::decode(&bytes, 20).unwrap();
    let mut cb = vec![0xe6; 9];
    if nested_child {
        cb.extend(callback_playback(b'c', 0, b"NEST"));
    }
    cb.extend(timer_create(b'p', 0.1));
    cb.extend(timer_wait(b'p'));
    cb.extend([0x0b, 0, 0, 1]);
    let split = cb.len();
    if tail_text {
        cb.extend(callback_text(b"Tail%K%P"));
    } else {
        cb.extend(timer_create(b't', 0.2));
        cb.extend(timer_wait(b't'));
    }
    cb.extend([0x0b, 1, 0, 1]);
    let end = cb.len();
    cb[1..5].copy_from_slice(&(split as u32).to_le_bytes());
    cb[5..9].copy_from_slice(&(end as u32).to_le_bytes());
    if root_text {
        cb.extend(callback_text(b"Callback root%K%P"));
    } else {
        cb.extend(timer_create(b'r', 0.3));
        cb.extend(timer_wait(b'r'));
    }
    let callback_return = cb.len();
    cb.push(5);
    let callback = NativeProgram::decode(&cb, 30).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false; 2], 0).unwrap(), 3);
    let mut nested_bytes = timer_create(b'n', 0.05);
    nested_bytes.extend(timer_wait(b'n'));
    nested_bytes.push(5);
    let nested = NativeProgram::decode(&nested_bytes, 10).unwrap();
    let mut scene = callback_wait_scene();
    let mut host = Host::default();
    let mut text_host = CallbackTextHost::default();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
        .unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    make_callback_ready(&mut vm, &mut scene);
    vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
    vm.validate_callback_instruction().unwrap();
    vm.begin_parallel().unwrap();
    if root_text {
        vm.step_text(&mut text, &mut text_host, &[83]).unwrap();
    } else {
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    }
    assert_eq!(vm.depth(), 1);
    assert_eq!(vm.control().pc(), callback_return);
    assert!(vm
        .dispatch_parallel_batch(&mut ParallelNoTransition)
        .unwrap());
    assert_eq!(vm.depth(), 0);
    assert!(!vm.callback_active_context());
    if nested_child {
        vm.step_pna_playback(&mut scene, &mut host, LIMITS, 16)
            .unwrap();
    }
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    vm.observe_parallel_batch().unwrap();
    assert!(!vm
        .dispatch_parallel_batch(&mut ParallelNoTransition)
        .unwrap());
    vm.observe_parallel_batch().unwrap();
    if nested_child {
        make_callback_ready(&mut vm, &mut scene);
        assert!(vm
            .dispatch_parallel_batch(&mut ParallelNoTransition)
            .unwrap());
        vm.dispatch_ready_pna_callback(|_| Some(&nested)).unwrap();
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        assert_eq!(vm.depth(), 1);
        assert!(vm.callback_active_context());
        vm.observe_parallel_batch().unwrap();
        // Native parent-child oracle: completing the nested timer alone
        // cannot consume the older context1 prefix registration.
        vm.advance_timers(50);
        vm.consume_timer_events();
        assert!(!vm
            .dispatch_parallel_batch(&mut ParallelNoTransition)
            .unwrap());
        assert_eq!(vm.depth(), 1);
        vm.observe_parallel_batch().unwrap();
    }
    vm.advance_timers(100);
    vm.consume_timer_events();
    assert!(vm
        .dispatch_parallel_batch(&mut ParallelNoTransition)
        .unwrap());
    if nested_child {
        assert!(matches!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::Returned { .. }
        ));
        assert_eq!(vm.depth(), 0);
        assert!(!vm.callback_active_context());
    }
    vm.step(|_| None).unwrap();
    assert!(vm.control().flags()[0]);
    if tail_text {
        vm.step_text(&mut text, &mut text_host, &[83]).unwrap();
    } else {
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        vm.step_timer(wide, TIMER_SETTINGS).unwrap();
    }
    vm.observe_parallel_batch().unwrap();
    if tail_text {
        let wait = vm.pending_text().unwrap();
        vm.advance_text(wait, &mut text_host).unwrap();
    } else {
        vm.advance_timers(200);
        vm.consume_timer_events();
    }
    assert!(!vm
        .dispatch_parallel_batch(&mut ParallelNoTransition)
        .unwrap());
    vm.observe_parallel_batch().unwrap();
    assert!(
        vm.dispatch_parallel_batch(&mut ParallelNoTransition)
            .unwrap(),
        "tail_text={tail_text} root_text={root_text} timer={} text={:?} pc={}",
        vm.has_pending_timer_wait(),
        vm.pending_text(),
        vm.control().pc()
    );
    vm.step(|_| None).unwrap();
    assert!(vm.control().flags()[1]);
    assert!(vm.parallel_child_at_bound());
    vm.observe_parallel_batch().unwrap();
    let mut saved = vm.clone();
    for timeline in [&mut vm, &mut saved] {
        assert!(!timeline
            .dispatch_parallel_batch(&mut ParallelNoTransition)
            .unwrap());
        assert!(!timeline.parallel_active());
        assert_eq!(timeline.depth(), 1);
        assert!(timeline.callback_active_context());
        assert_eq!(timeline.control().pc(), callback_return);
        if root_text {
            let wait = timeline.pending_text().unwrap();
            timeline.advance_text(wait, &mut text_host).unwrap();
        } else {
            timeline.advance_timers(300);
            timeline.consume_timer_events();
        }
        assert_eq!(
            timeline.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForTimer
        );
        assert_eq!(timeline.depth(), 1);
        timeline.advance_timers(4000);
        timeline.consume_timer_events();
        assert!(matches!(
            timeline.step(|_| None).unwrap(),
            ScriptStepOutcome::Returned { .. }
        ));
        assert_eq!(timeline.depth(), 0);
        assert!(!timeline.callback_active_context());
        assert_eq!(timeline.location().pc, bytes.len() - 1);
    }
}

#[test]
fn callback_created_parallel_preserves_root_frames_and_old_timer_through_full_lifecycle() {
    for (tail_text, root_text) in [(false, false), (true, false), (false, true)] {
        exercise_callback_created_parallel(tail_text, root_text, false);
    }
}

#[test]
fn callback_created_parallel_keeps_parent_and_child_callback_stacks_independent() {
    // round110-e6-parent-child-callback-oracle: both contexts own a callback
    // frame concurrently; child returns and drains before the parent resumes.
    exercise_callback_created_parallel(false, false, true);
}

#[test]
fn callback_created_parallel_rejects_old_text_and_early_return_before_mutation() {
    for (old_text, input_timer) in [(false, false), (true, false), (false, true)] {
        let mut bytes = callback_playback(b'a', 0, b"CB");
        if old_text {
            bytes.extend(callback_text(b"Old root%K%P"));
        } else {
            bytes.extend(timer_create(b'o', 4.0));
            let mut wait = timer_wait(b'o');
            wait[3] = u8::from(input_timer);
            bytes.extend(wait);
        }
        let root = NativeProgram::decode(&bytes, 20).unwrap();
        let callback = NativeProgram::decode(
            &[
                0xe6, 13, 0, 0, 0, 17, 0, 0, 0, 0x0b, 0, 0, 1, 0x0b, 1, 0, 1, 5,
            ],
            10,
        )
        .unwrap();
        let mut vm =
            NativeScriptVm::new(NativeControlVm::new(&root, vec![false; 2], 0).unwrap(), 3);
        vm.set_timer_input_enabled(true);
        let mut scene = scene(true);
        let mut host = CallbackTextHost::default();
        let mut text = TextState::default();
        text.read_lines.insert(vec![83], ReadLines::new(1));
        vm.step_pna_playback(&mut scene, &mut Host::default(), LIMITS, 16)
            .unwrap();
        if old_text {
            vm.step_text(&mut text, &mut host, &[83]).unwrap();
        } else {
            vm.step_timer(wide, TIMER_SETTINGS).unwrap();
            vm.step_timer(wide, TIMER_SETTINGS).unwrap();
        }
        make_callback_ready(&mut vm, &mut scene);
        vm.dispatch_ready_pna_callback(|_| Some(&callback)).unwrap();
        if old_text || input_timer {
            assert!(matches!(
                vm.begin_parallel(),
                Err(advhd_vm::parallel::ParallelExecutionError::UnsupportedContext { pc: 0 })
            ));
            assert!(!vm.parallel_active());
            assert_eq!(vm.control().pc(), 0);
            assert_eq!(vm.has_pending_timer_wait(), !old_text);
            if input_timer {
                vm.finish_callback_batch();
                assert!(vm.has_pending_timer_wait());
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForTimer
                );
                vm.advance_timers(4000);
                vm.consume_timer_events();
                assert!(!vm.has_pending_timer_wait());
                assert_eq!(vm.control().pc(), 0);
                continue;
            }
        } else {
            vm.begin_parallel().unwrap();
            assert!(matches!(
                vm.step(|_| None),
                Err(advhd_vm::SessionError::UnsupportedCallbackContext { pc: 17 })
            ));
            assert!(matches!(
                vm.dispatch_parallel_batch(&mut ParallelNoTransition),
                Err(advhd_vm::parallel::ParallelExecutionError::UnsupportedContext { pc: 17 })
            ));
            assert!(!vm.parallel_child_dispatch_active());
            assert_eq!(vm.control().pc(), 17);
            assert!(vm.has_pending_timer_wait());
        }
        assert_eq!(vm.depth(), 1);
        assert!(vm.callback_batch_active());
        assert_eq!(vm.control().flags(), &[false, false]);
    }
}

use advhd_vm::*;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone)]
struct Snapshot<'p, 'b> {
    vm: NativeScriptVm<'p, 'b>,
    read: BTreeMap<Vec<u16>, ReadLines>,
    pending: Vec<TextHistoryEntry>,
    current: TextSubmission,
}
#[derive(Default)]
struct Host {
    reject_prepare: bool,
    reject_capture: bool,
    colors: Vec<bool>,
    finishes: usize,
    use_name_window: bool,
}
impl TextAdvanceHost for Host {
    type Error = &'static str;
    fn finish_unvoiced_page(&mut self) -> Result<(), Self::Error> {
        if self.reject_capture {
            return Err("finish page");
        }
        self.finishes += 1;
        Ok(())
    }
}
impl<'p, 'b: 'p> TextHost<'p, 'b> for Host {
    type Error = &'static str;
    type Checkpoint = Option<Rc<Snapshot<'p, 'b>>>;
    fn decode_text(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error> {
        if !bytes.is_ascii() {
            return Err("encoding");
        }
        Ok(bytes.iter().map(|&b| u16::from(b)).collect())
    }
    fn use_name_window(&self) -> bool {
        self.use_name_window
    }
    fn prepare_unvoiced_text(
        &self,
        s: &TextSubmission,
    ) -> Result<TextHistoryContext<Self::Checkpoint>, Self::Error> {
        if self.reject_prepare || s.script != [83] {
            return Err("configuration");
        }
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
    ) -> Result<Self::Checkpoint, Self::Error> {
        if self.reject_capture {
            return Err("capture");
        }
        let current = text.current.clone().unwrap();
        let snapshot = Snapshot {
            vm: vm.clone(),
            read: text.read_lines.clone(),
            pending: text.history.pending().to_vec(),
            current: current.clone(),
        };
        self.colors.push(current.was_read);
        Ok(Some(Rc::new(snapshot)))
    }
    fn complete_empty_page(&mut self, was_read: bool) -> Result<(), Self::Error> {
        self.finish_unvoiced_page()?;
        self.colors.push(was_read);
        Ok(())
    }
}
fn body(text: &[u8], flag: u8) -> Vec<u8> {
    let mut b = vec![0x14, 0, 0, 0, 0, 0];
    b.extend(text);
    b.extend([0, flag, 0x0b, 0, 0, 1]);
    b
}

#[test]
fn named_timer_elapses_while_only_the_text_input_is_waiting() {
    let mut bytes = b"\x11timer\0\0".to_vec();
    bytes.extend(0.04f32.to_le_bytes());
    bytes.extend(body(b"Held%K%P", 0));
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    vm.step_timer(
        |n| Ok::<_, ()>(n.iter().map(|&b| u16::from(b)).collect()),
        TimerSettings {
            speed: 0,
            fast: false,
        },
    )
    .unwrap();
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let wait = vm.pending_text().unwrap();
    let pc = vm.location().pc;
    assert_eq!(vm.advance_timers(16), 0);
    assert_eq!(vm.consume_timer_events(), 0);
    assert_eq!(vm.advance_timers(24), 1);
    assert_eq!(vm.consume_timer_events(), 1);
    assert_eq!(vm.consume_timer_events(), 0);
    assert!(vm.timers().iter().next().is_none());
    assert_eq!(vm.pending_text(), Some(wait));
    assert_eq!(vm.location().pc, pc);
    assert_eq!(
        vm.advance_text(wait, &mut host).unwrap(),
        TextAdvance::Resumed { pc: wait.next_pc }
    );
    assert_eq!(
        vm.advance_text(wait, &mut host).unwrap(),
        TextAdvance::Ignored
    );
}

#[test]
fn pna_clock_frames_and_completion_do_not_consume_the_text_input() {
    let bytes = body(b"Held%K%P", 0);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let wait = vm.pending_text().unwrap();
    let pc = vm.location().pc;
    let mut bank = PnaAnimationBank::default();
    for (frame, fraction) in [(0, 0.), (1, 0.5), (2, 1.)] {
        bank.register(
            vec![65],
            PnaKey {
                frame,
                fraction,
                flag: false,
            },
        )
        .unwrap();
    }
    bank.play_once(&[65], 240, 0, 16).unwrap();
    let mut scene: SceneState<StandardGraphic<()>, ()> = SceneState::default();
    assert!(scene
        .insert_layer(
            vec![76],
            SceneLayer {
                associated_name: vec![],
                payload: StandardGraphic {
                    kind: GraphicKind::Pna,
                    pna: Some(bank),
                    identity: GraphicIdentity {
                        archive: vec![],
                        resource: vec![]
                    },
                    enabled: true,
                    option: 1,
                    association_mode: 0,
                    vectors: [[0.; 3], [0.; 3], [1.; 3]],
                    color: [1.; 4],
                    source_rect: None,
                    effects: vec![],
                    payload: (),
                    secondary_mask: None,
                    secondary_mask_offset: [0.; 2],
                    animations: Default::default(),
                }
            }
        )
        .is_ok());
    assert!(scene.animation_running());
    assert_eq!(vm.advance_pna_animations(&mut scene, 16), 0);
    assert_eq!(
        scene
            .layer(&[76])
            .unwrap()
            .payload
            .pna
            .as_ref()
            .unwrap()
            .visible_frame(),
        Some(0)
    );
    assert_eq!(vm.advance_pna_animations(&mut scene, 104), 0);
    assert_eq!(
        scene
            .layer(&[76])
            .unwrap()
            .payload
            .pna
            .as_ref()
            .unwrap()
            .visible_frame(),
        Some(1)
    );
    assert_eq!(vm.advance_pna_animations(&mut scene, 120), 1);
    assert!(!scene.animation_running());
    assert_eq!(vm.consume_pna_events(), 1);
    assert_eq!(vm.consume_pna_events(), 0);
    assert_eq!(vm.pending_text(), Some(wait));
    assert_eq!(vm.location().pc, pc);
    assert_eq!(
        vm.advance_text(wait, &mut host).unwrap(),
        TextAdvance::Resumed { pc: wait.next_pc }
    );
}

#[test]
fn text_checkpoint_precedes_archival_and_all_dispatch_stays_waiting() {
    let bytes = body(b"One\\nTwo%K%P", 0);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    let ScriptStepOutcome::TextDispatched(wait) =
        vm.step_text(&mut text, &mut host, &[83]).unwrap()
    else {
        panic!()
    };
    assert_eq!(wait.next_pc, bytes.len() - 4);
    assert_eq!(host.colors, [false]);
    assert_eq!(
        text.current.as_ref().unwrap().markup.text,
        "One\nTwo".encode_utf16().collect::<Vec<_>>()
    );
    assert!(!text.current.as_ref().unwrap().had_history);
    assert!(text.history.pending().is_empty());
    assert_eq!(text.history.records().len(), 1);
    assert!(text.history.previous().unwrap().checkpoint.is_none());
    let saved = text.history.records()[0]
        .checkpoint
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(saved.pending, text.history.records()[0].entries);
    assert_eq!(saved.vm.pending_text(), Some(wait));
    assert!(saved.read[&vec![83]].was_read(0).unwrap());
    assert_eq!(saved.current, *text.current.as_ref().unwrap());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(wait)
    );
    assert_eq!(
        vm.step_text(&mut text, &mut host, &[83]).unwrap(),
        ScriptStepOutcome::WaitingForText(wait)
    );
    let mut scene: SceneState<(), ()> = Default::default();
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(wait)
    );
    let run = vm.run(8, |_| None, |_| {});
    assert_eq!(
        run,
        RunOutcome {
            steps: 0,
            stop: RunStop::WaitingForText(wait)
        }
    );
    assert_eq!(host.colors, [false]);
    assert_eq!(vm.control().flags(), &[false]);
    let mut restored = saved.vm.clone();
    assert_eq!(
        restored.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForText(wait)
    );
    text.read_lines.clear();
    assert!(saved.read[&vec![83]].was_read(0).unwrap());
}

#[test]
fn clearing_history_keeps_the_read_line_bit() {
    let mut bytes = body(b"One%K%P", 0);
    bytes.push(0x17);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    vm.advance_text(vm.pending_text().unwrap(), &mut host)
        .unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!(text.history.records().len(), 1);
    assert_eq!(
        vm.step_text(&mut text, &mut host, &[83]).unwrap(),
        ScriptStepOutcome::TextHistoryCleared
    );
    assert!(text.current.is_none());
    assert!(text.history.records().is_empty());
    assert!(text.history.previous().is_none());
    assert!(text.read_lines[&vec![83]].was_read(0).unwrap());
    assert_eq!(vm.control().flags(), &[true]);
}

#[test]
fn empty_page_completes_without_user_input_or_history_entry() {
    let bytes = body(b"%P", 0);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host {
        reject_capture: true,
        ..Default::default()
    };
    assert!(vm.step_text(&mut text, &mut host, &[83]).is_err());
    assert_eq!(vm.control().pc(), 0);
    assert!(!text.read_lines[&vec![83]].was_read(0).unwrap());
    host.reject_capture = false;
    assert_eq!(
        vm.step_text(&mut text, &mut host, &[83]).unwrap(),
        ScriptStepOutcome::EmptyTextPageCompleted
    );
    assert!(vm.pending_text().is_none());
    assert_eq!(host.finishes, 1);
    assert!(text.read_lines[&vec![83]].was_read(0).unwrap());
    assert!(text.history.records().is_empty());
    assert!(text.current.is_none());
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), &[true]);
}

#[test]
fn text_without_page_marker_can_wait_with_empty_speaker() {
    let bytes = body(b"Choose%K", 0);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    let result = vm.step_text(&mut text, &mut host, &[83]).unwrap();
    assert!(matches!(result, ScriptStepOutcome::TextDispatched(_)));
    assert!(!text.current.unwrap().markup.page_marker);
    assert!(text.read_lines[&vec![83]].was_read(0).unwrap());
    assert_eq!(text.history.records().len(), 1);
}

#[test]
fn text_failures_leave_pc_read_history_and_host_unchanged() {
    for (value, flag, prepare, capture) in [
        (&b"One%K%P"[..], 1, false, false),
        (&b"One%O%K%P"[..], 0, false, false),
        (&b"One%K"[..], 0xff, false, false),
        (&b"\\n%K%P"[..], 0, false, false),
        (&b"\xff%K%P"[..], 0, false, false),
        (&b"One%K%P"[..], 0, true, false),
        (&b"One%K%P"[..], 0, false, true),
    ] {
        let bytes = body(value, flag);
        let program = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm =
            NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
        let mut text = TextState::default();
        text.read_lines.insert(vec![83], ReadLines::new(1));
        let mut host = Host {
            reject_prepare: prepare,
            reject_capture: capture,
            ..Default::default()
        };
        assert!(vm.step_text(&mut text, &mut host, &[83]).is_err());
        assert_eq!(vm.control().pc(), 0);
        assert!(vm.pending_text().is_none());
        assert!(!text.read_lines[&vec![83]].was_read(0).unwrap());
        assert!(text.current.is_none());
        assert!(text.history.pending().is_empty());
        assert!(text.history.records().is_empty());
        assert!(host.colors.is_empty());
    }
}

#[test]
fn previously_read_text_uses_old_color_and_preserves_bit() {
    let bytes = body(b"Again%K%P", 0);
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    let mut read = ReadLines::new(1);
    read.mark_read(0).unwrap();
    text.read_lines.insert(vec![83], read);
    let mut host = Host::default();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    assert_eq!(host.colors, [true]);
    assert_eq!(text.read_lines[&vec![83]].bits(), &[1]);
}

#[test]
fn advance_is_atomic_and_duplicate_input_cannot_consume_next_wait() {
    let mut bytes = body(b"First%K%P", 0);
    bytes.truncate(bytes.len() - 4);
    bytes.extend(body(b"Second%K%P", 0));
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut text = TextState::default();
    text.read_lines.insert(vec![83], ReadLines::new(1));
    let mut host = Host::default();
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let first = vm.pending_text().unwrap();
    host.reject_capture = true;
    assert!(vm.advance_text(first, &mut host).is_err());
    assert_eq!(vm.pending_text(), Some(first));
    assert_eq!(host.finishes, 0);
    host.reject_capture = false;
    assert_eq!(
        vm.advance_text(first, &mut host).unwrap(),
        TextAdvance::Resumed { pc: first.next_pc }
    );
    assert_eq!(
        vm.advance_text(first, &mut host).unwrap(),
        TextAdvance::Ignored
    );
    vm.step_text(&mut text, &mut host, &[83]).unwrap();
    let second = vm.pending_text().unwrap();
    assert_ne!(second.id, first.id);
    assert_eq!(
        vm.advance_text(first, &mut host).unwrap(),
        TextAdvance::Ignored
    );
    assert_eq!(host.finishes, 1);
    assert_eq!(vm.pending_text(), Some(second));
    assert_eq!(text.history.records().len(), 2);
    assert!(text.current.as_ref().unwrap().had_history);
}

impl SpeakerHost for Host {
    type Error = &'static str;
    fn translation_enabled(&self) -> bool {
        false
    }
    fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error> {
        assert!(bytes.is_ascii());
        Ok(bytes.iter().map(|&byte| u16::from(byte)).collect())
    }
    fn show_name_component(
        &mut self,
        raw: &[u16],
        display: &[u16],
        alignment: u16,
    ) -> Result<bool, Self::Error> {
        assert_eq!(raw, "%LCAlice".encode_utf16().collect::<Vec<_>>());
        assert_eq!(display, "Alice".encode_utf16().collect::<Vec<_>>());
        assert_eq!(alignment, 1);
        Ok(true)
    }
    fn clear_name_component_and_hide(&mut self) -> Result<(), Self::Error> {
        panic!("unexpected clear")
    }
}

#[test]
fn named_text_with_name_window_preserves_raw_name_in_history_and_checkpoint() {
    let mut bytes = b"\x15%LCAlice\0\0".to_vec();
    bytes.extend(body(b"Body%K%P", 0));
    let program = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
    let mut host = Host {
        use_name_window: true,
        ..Default::default()
    };
    vm.step_speaker(&mut host).unwrap();
    let raw_name = "%LCAlice".encode_utf16().collect::<Vec<_>>();
    let mut state = TextState::default();
    state.read_lines.insert(vec![83], ReadLines::new(1));
    let ScriptStepOutcome::TextDispatched(wait) =
        vm.step_text(&mut state, &mut host, &[83]).unwrap()
    else {
        panic!()
    };
    let record = &state.history.records()[0];
    assert_eq!(record.speaker, raw_name);
    assert_eq!(state.history.previous().unwrap().speaker, raw_name);
    assert_eq!(vm.speaker_name(), raw_name);
    let saved = record.checkpoint.as_ref().unwrap();
    assert_eq!(saved.vm.speaker_name(), raw_name);
    assert_eq!(saved.vm.pending_text(), Some(wait));
    assert_eq!(saved.pending, record.entries);
    assert_eq!(
        saved.current.markup.text,
        "Body".encode_utf16().collect::<Vec<_>>()
    );
    assert_eq!(
        saved.current.raw_text,
        "Body%K%P".encode_utf16().collect::<Vec<_>>()
    );
    assert_eq!(host.colors, [false]);
}

#[test]
fn named_inline_mode_and_host_failures_preserve_name_pc_read_and_history() {
    for (use_name_window, reject_prepare, reject_capture) in [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut bytes = b"\x15%LCAlice\0\0".to_vec();
        let text_pc = bytes.len();
        bytes.extend(body(b"Body%K%P", 0));
        let program = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm =
            NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 4);
        let mut host = Host {
            use_name_window,
            reject_prepare,
            reject_capture,
            ..Default::default()
        };
        vm.step_speaker(&mut host).unwrap();
        let name = vm.speaker_name().to_vec();
        let mut state = TextState::default();
        state.read_lines.insert(vec![83], ReadLines::new(1));
        let result = vm.step_text(&mut state, &mut host, &[83]);
        if use_name_window {
            assert!(matches!(result, Err(TextError::Host(_))));
        } else {
            assert!(matches!(result, Err(TextError::Unsupported { pc }) if pc == text_pc));
        }
        assert_eq!(vm.control().pc(), text_pc);
        assert_eq!(vm.speaker_name(), name);
        assert!(vm.pending_text().is_none());
        assert!(!state.read_lines[&vec![83]].was_read(0).unwrap());
        assert!(state.current.is_none());
        assert!(state.history.pending().is_empty() && state.history.records().is_empty());
        assert!(host.colors.is_empty());
    }
}

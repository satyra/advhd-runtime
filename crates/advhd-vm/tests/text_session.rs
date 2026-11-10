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
}
fn body(text: &[u8], flag: u8) -> Vec<u8> {
    let mut b = vec![0x14, 0, 0, 0, 0, 0];
    b.extend(text);
    b.extend([0, flag, 0x0b, 0, 0, 1]);
    b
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
fn text_failures_leave_pc_read_history_and_host_unchanged() {
    for (value, flag, prepare, capture) in [
        (&b"One%K%P"[..], 1, false, false),
        (&b"One%O%K%P"[..], 0, false, false),
        (&b"One%K"[..], 0, false, false),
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

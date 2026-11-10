use advhd_vm::*;

#[test]
fn checkpoint_retains_call_stack_flags_and_float_bits() {
    let root = NativeProgram::decode(b"\x04A\0\x0b\0\0\0", 4).unwrap();
    let child = NativeProgram::decode(b"\x0b\0\0\x01\x09\0\0\0\0\0\x80\x3f\x05", 4).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&root, vec![false], vec![-0.0], 0).unwrap(),
        4,
    );
    vm.step(|_| Some(&child)).unwrap();
    let saved = vm.clone();
    vm.step(|_| None).unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().numbers(), &[1.0]);
    assert_eq!(saved.control().numbers()[0].to_bits(), (-0.0f32).to_bits());
    assert_eq!(saved.control().flags(), &[false]);
    assert_eq!(saved.depth(), 1);
    let mut restored = saved;
    for _ in 0..3 {
        restored.step(|_| None).unwrap();
    }
    assert_eq!(restored.depth(), 0);
    assert_eq!(restored.location().pc, 3);
    assert_eq!(restored.control().flags(), &[true]);
    restored.step(|_| None).unwrap();
    assert_eq!(restored.control().flags(), &[false]);
    assert_eq!(vm.depth(), 1);
}

#[test]
fn checkpoint_retains_timer_clock_and_unconsumed_completion() {
    let mut bytes = vec![0x11, b't', 0, 0];
    bytes.extend(0.5f32.to_le_bytes());
    bytes.extend([0x12, b't', 0, 0, 0]);
    let program = NativeProgram::decode(&bytes, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 4);
    let decode =
        |s: &[u8]| -> Result<Vec<u16>, ()> { Ok(s.iter().map(|&b| u16::from(b)).collect()) };
    let settings = TimerSettings {
        speed: 0,
        fast: false,
    };
    vm.step_timer(decode, settings).unwrap();
    vm.step_timer(decode, settings).unwrap();
    assert_eq!(vm.advance_timers(499), 0);
    let mut running = vm.clone();
    assert_eq!(vm.advance_timers(1), 1);
    let mut queued = vm.clone();
    assert_eq!(vm.consume_timer_events(), 1);
    assert_eq!(
        queued.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(queued.consume_timer_events(), 1);
    assert_eq!(running.consume_timer_events(), 0);
    assert_eq!(running.advance_timers(1), 1);
    assert_eq!(running.consume_timer_events(), 1);
    assert_eq!(running.control().pc(), bytes.len());
}

#[test]
fn checkpoint_retains_window_phase_and_request_identity() {
    let program = NativeProgram::decode(&[0x16, 0, 0], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 4);
    let ScriptStepOutcome::MessageWindowRequested(request) = vm.step(|_| None).unwrap() else {
        panic!()
    };
    vm.message_window_applied(request.id, true).unwrap();
    let mut saved = vm.clone();
    vm.message_window_effect_changed(request.id, false).unwrap();
    assert_eq!(vm.control().pc(), 3);
    assert_eq!(
        saved.pending_message_window(),
        Some((request, MessageWindowPhase::Effect))
    );
    assert_eq!(saved.control().pc(), 0);
    saved
        .message_window_effect_changed(request.id, false)
        .unwrap();
    assert_eq!(saved.control().pc(), 3);
}

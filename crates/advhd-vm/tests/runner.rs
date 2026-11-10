use advhd_vm::{NativeControlVm, NativeProgram, NativeScriptVm, RunStop, SessionError, VmError};

#[test]
fn budget_slices_preserve_state_and_do_not_execute_extra_steps() {
    let program = NativeProgram::decode(&[2, 0, 0, 0, 0], 1)
        .unwrap()
        .with_origin("loop".into());
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut trace = Vec::new();
    assert_eq!(
        vm.run(0, |_| None, |_| panic!("zero budget must not step"))
            .steps,
        0
    );
    for budget in [2, 3] {
        let result = vm.run(budget, |_| None, |r| trace.push(r));
        assert_eq!(result.steps, budget);
        assert_eq!(result.stop, RunStop::BudgetExhausted);
    }
    let mut other = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut combined = Vec::new();
    other.run(5, |_| None, |r| combined.push(r));
    assert_eq!(trace, combined);
    assert_eq!(vm.location(), other.location());
}

#[test]
fn trace_preserves_call_origins_and_stops_at_unknown_without_consuming_it() {
    let root = NativeProgram::decode(b"\x04B\0\xff", 2)
        .unwrap()
        .with_origin("base.arc#0".into());
    let child = NativeProgram::decode(b"\x0b\0\0\x01\x05", 2)
        .unwrap()
        .with_origin("patch.cmv#3".into());
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 2);
    let mut records = Vec::new();
    vm.run(1, |_| Some(&child), |r| records.push(r));
    assert_eq!(vm.location().origin, Some("patch.cmv#3"));
    let frames: Vec<_> = vm.call_stack().collect();
    assert_eq!(frames[0].origin, Some("base.arc#0"));
    assert_eq!(frames[0].return_pc, 3);
    let result = vm.run(10, |_| None, |r| records.push(r));
    assert_eq!(result.steps, 2);
    assert_eq!(
        result.stop,
        RunStop::Blocked(SessionError::Control(VmError::UnsupportedOpcode {
            pc: 3,
            opcode: 255
        }))
    );
    assert_eq!(vm.location().origin, Some("base.arc#0"));
    assert_eq!(vm.depth(), 0);
    assert_eq!(vm.control().flags(), &[true]);
    let failed = records.last().unwrap();
    assert_eq!(failed.before, failed.after);
    assert_eq!(vm.run(1, |_| None, |_| {}).stop, result.stop);
}

#[test]
fn physical_eof_and_missing_target_are_distinct_from_budget() {
    let empty = NativeProgram::decode(&[], 0).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&empty, vec![], 0).unwrap(), 0);
    assert_eq!(vm.run(1, |_| None, |_| {}).stop, RunStop::AtEndOfBody);
    let call = NativeProgram::decode(b"\x04B\0", 1).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&call, vec![], 0).unwrap(), 1);
    let result = vm.run(5, |_| None, |_| {});
    assert_eq!(result.steps, 0);
    assert_eq!(
        result.stop,
        RunStop::Blocked(SessionError::MissingTarget { pc: 0 })
    );
    assert_eq!(vm.control().pc(), 0);
}

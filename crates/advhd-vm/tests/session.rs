use advhd_vm::{
    NativeControlVm, NativeProgram, NativeScriptVm, ScriptStepOutcome, SessionError, VmError,
};

#[test]
fn nested_calls_share_variables_and_restore_exact_continuations() {
    let root = NativeProgram::decode(b"\x04A\0\x0b\0\0\0\xff", 3).unwrap();
    let a = NativeProgram::decode(b"\x04B\0\x05", 2).unwrap();
    let b = NativeProgram::decode(b"\x0b\0\0\x01\x09\0\0\0\0\0\x80\x3f\x05", 3).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&root, vec![false], vec![0.0], 0).unwrap(),
        2,
    );
    let resolver = |name: &[u8]| match name {
        b"A" => Some(&a),
        b"B" => Some(&b),
        _ => None,
    };
    assert_eq!(
        vm.step(resolver).unwrap(),
        ScriptStepOutcome::Called {
            from: 0,
            return_pc: 3
        }
    );
    vm.step(resolver).unwrap();
    assert_eq!(vm.depth(), 2);
    vm.step(resolver).unwrap();
    vm.step(resolver).unwrap();
    assert_eq!(vm.control().flags(), &[true]);
    assert_eq!(vm.control().numbers(), &[1.0]);
    assert_eq!(
        vm.step(resolver).unwrap(),
        ScriptStepOutcome::Returned { from: 12, to: 3 }
    );
    assert_eq!(
        vm.step(resolver).unwrap(),
        ScriptStepOutcome::Returned { from: 3, to: 3 }
    );
    assert_eq!(vm.depth(), 0);
    vm.step(resolver).unwrap();
    assert_eq!(vm.control().flags(), &[false]);
    assert_eq!(
        vm.step(resolver),
        Err(SessionError::Control(VmError::UnsupportedOpcode {
            pc: 7,
            opcode: 255
        }))
    );
}

#[test]
fn failed_calls_and_empty_returns_preserve_state() {
    let root = NativeProgram::decode(b"\x04A\0\x05", 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![true], 0).unwrap(), 1);
    assert_eq!(
        vm.step(|_| None),
        Err(SessionError::MissingTarget { pc: 0 })
    );
    assert_eq!(vm.depth(), 0);
    assert_eq!(vm.control().pc(), 0);
    vm.step(|_| Some(&root)).unwrap();
    assert_eq!(
        vm.step(|_| panic!("resolver must not run past depth budget")),
        Err(SessionError::DepthLimit { pc: 0, limit: 1 })
    );
    assert_eq!(vm.depth(), 1);
    assert_eq!(vm.control().pc(), 0);
    assert_eq!(vm.control().flags(), &[true]);
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![], 3).unwrap(), 1);
    assert_eq!(vm.step(|_| None), Err(SessionError::EmptyStack { pc: 3 }));
    assert_eq!(vm.control().pc(), 3);
}

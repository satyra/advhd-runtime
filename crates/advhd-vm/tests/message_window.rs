use advhd_vm::{
    MessageWindowOperation as Op, MessageWindowPhase as Phase, MessageWindowProgress as Progress,
    NativeControlVm, NativeProgram, NativeScriptVm, RunStop, ScriptStepOutcome, SessionError,
    VmError,
};

#[test]
fn normalized_requests_match_768_original_fragment_cases() {
    for first in 0..=255u8 {
        for second in [0, 1, 255] {
            let body = [0x16, first, second];
            let program = NativeProgram::decode(&body, 1).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let ScriptStepOutcome::MessageWindowRequested(r) = vm.step(|_| None).unwrap() else {
                panic!("expected request")
            };
            assert_eq!(r.raw, [first, second]);
            assert_eq!(
                r.operation,
                match first {
                    0 => Op::Close,
                    255 => Op::Reset,
                    _ => Op::Open,
                }
            );
            assert_eq!(r.callback_argument, first != 255 && second != 0);
            assert_eq!(r.end_dispatch_batch, first != 255 && second == 0);
            if r.end_dispatch_batch {
                assert_eq!(
                    vm.message_window_applied(r.id, true).unwrap(),
                    Progress::WaitingForEffect
                );
                assert_eq!(vm.control().pc(), 0);
                assert_eq!(
                    vm.message_window_effect_changed(r.id, false).unwrap(),
                    Progress::Completed { from: 0, to: 3 }
                );
            } else {
                assert_eq!(
                    vm.message_window_applied(r.id, true).unwrap(),
                    Progress::Completed { from: 0, to: 3 }
                );
            }
        }
    }
}

#[test]
fn pending_request_waits_without_reissuing_and_rejects_stale_events() {
    let program = NativeProgram::decode(&[0x16, 0, 0, 0x16, 1, 0, 0xff], 3).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
    let RunStop::WaitingForMessageWindow(r) = vm.run(10, |_| None, |_| {}).stop else {
        panic!()
    };
    for _ in 0..3 {
        assert_eq!(
            vm.step(|_| panic!("resolver must not run while waiting"))
                .unwrap(),
            ScriptStepOutcome::WaitingForMessageWindow(r)
        );
    }
    assert_eq!(
        vm.message_window_effect_changed(r.id, false),
        Err(SessionError::MessageWindowPhaseMismatch)
    );
    assert_eq!(
        vm.message_window_applied(r.id + 1, false),
        Err(SessionError::MessageWindowTokenMismatch {
            expected: r.id,
            received: r.id + 1
        })
    );
    assert_eq!(vm.pending_message_window(), Some((r, Phase::Application)));
    vm.message_window_applied(r.id, true).unwrap();
    assert_eq!(
        vm.message_window_applied(r.id, false),
        Err(SessionError::MessageWindowPhaseMismatch)
    );
    assert_eq!(
        vm.message_window_effect_changed(r.id, true).unwrap(),
        Progress::WaitingForEffect
    );
    vm.message_window_effect_changed(r.id, false).unwrap();
    assert_eq!(vm.control().pc(), 3);
    assert_eq!(
        vm.message_window_effect_changed(r.id, false),
        Err(SessionError::NoMessageWindowRequest)
    );
    let RunStop::WaitingForMessageWindow(next) = vm.run(10, |_| None, |_| {}).stop else {
        panic!()
    };
    assert_ne!(r.id, next.id);
    assert!(matches!(
        vm.message_window_applied(r.id, false),
        Err(SessionError::MessageWindowTokenMismatch { .. })
    ));
    vm.message_window_applied(next.id, false).unwrap();
    assert_eq!(
        vm.run(10, |_| None, |_| {}).stop,
        RunStop::Blocked(SessionError::Control(VmError::UnsupportedOpcode {
            pc: 6,
            opcode: 255
        }))
    );
}

#[test]
fn window_wait_inside_call_preserves_return_frame_and_shared_state() {
    let root = NativeProgram::decode(b"\x04B\0\xff", 2)
        .unwrap()
        .with_origin("root".into());
    let child = NativeProgram::decode(&[0x16, 1, 0, 0x0b, 0, 0, 1, 5], 3)
        .unwrap()
        .with_origin("child".into());
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&root, vec![false], 0).unwrap(), 1);
    let outcome = vm.run(10, |_| Some(&child), |_| {});
    assert_eq!(outcome.steps, 1);
    let RunStop::WaitingForMessageWindow(r) = outcome.stop else {
        panic!()
    };
    assert_eq!(vm.location().origin, Some("child"));
    assert_eq!(vm.depth(), 1);
    assert_eq!(vm.call_stack().next().unwrap().return_pc, 3);
    vm.message_window_applied(r.id, true).unwrap();
    vm.message_window_effect_changed(r.id, false).unwrap();
    let result = vm.run(10, |_| None, |_| {});
    assert_eq!(result.steps, 2);
    assert_eq!(vm.location().origin, Some("root"));
    assert_eq!(vm.control().flags(), &[true]);
    assert_eq!(vm.depth(), 0);
}

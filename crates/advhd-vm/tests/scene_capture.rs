use advhd_vm::{
    NativeControlVm, NativeProgram, NativeScriptVm, RunStop, SceneCaptureProgress,
    ScriptStepOutcome, SessionError,
};

#[test]
fn capture_blocks_mutation_and_only_matching_completion_resumes_once() {
    let program = NativeProgram::decode(&[0x64, 0, 0x0b, 0, 0, 1, 0x64, 0], 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![false], 0).unwrap(), 8);
    let first = match vm.step(|_| panic!("no call expected")).unwrap() {
        ScriptStepOutcome::SceneCaptureRequested(request) => request,
        other => panic!("{other:?}"),
    };
    for _ in 0..3 {
        let result = vm.run(100, |_| panic!("must stay paused"), |_| {});
        assert_eq!(result.steps, 0);
        assert_eq!(result.stop, RunStop::WaitingForSceneCapture(first));
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(vm.control().flags(), [false]);
    }
    assert_eq!(
        vm.scene_captured(first.id + 1),
        Err(SessionError::SceneCaptureTokenMismatch {
            expected: first.id,
            received: first.id + 1,
        })
    );
    assert_eq!(vm.pending_scene_capture(), Some(first));
    assert_eq!(
        vm.scene_captured(first.id).unwrap(),
        SceneCaptureProgress { from: 0, to: 2 }
    );
    assert_eq!(
        vm.scene_captured(first.id),
        Err(SessionError::NoSceneCaptureRequest)
    );
    vm.step(|_| None).unwrap();
    assert_eq!(vm.control().flags(), [true]);
    let result = vm.run(100, |_| None, |_| {});
    let second = vm.pending_scene_capture().unwrap();
    assert_eq!(result.stop, RunStop::WaitingForSceneCapture(second));
    assert_ne!(first.id, second.id);
    assert!(vm.scene_captured(first.id).is_err());
    assert_eq!(vm.control().pc(), 6);
}

#[test]
fn unverified_modes_do_not_fall_back_to_mode_zero() {
    for mode in 1..=255 {
        let body = [0x64, mode];
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
        assert_eq!(
            vm.step(|_| None),
            Err(SessionError::UnsupportedSceneCaptureMode { pc: 0, mode })
        );
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(vm.pending_scene_capture(), None);
    }
}

#[test]
fn capture_preserves_call_frames_and_returns_to_original_program() {
    let caller = NativeProgram::decode(b"\x04sub\0\x0b\0\0\x01", 2).unwrap();
    let callee = NativeProgram::decode(&[0x64, 0, 5], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&caller, vec![false], 0).unwrap(), 1);
    vm.run(
        10,
        |name| {
            assert_eq!(name, b"sub");
            Some(&callee)
        },
        |_| {},
    );
    assert_eq!(vm.depth(), 1);
    let request = vm.pending_scene_capture().unwrap();
    vm.scene_captured(request.id).unwrap();
    assert_eq!(vm.depth(), 1);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::Returned { from: 2, to: 5 }
    );
    vm.step(|_| None).unwrap();
    assert_eq!(vm.depth(), 0);
    assert_eq!(vm.control().flags(), [true]);
}

#[test]
fn window_events_cannot_complete_scene_capture_or_the_reverse() {
    let program = NativeProgram::decode(&[0x16, 0, 0, 0x64, 0], 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
    vm.step(|_| None).unwrap();
    assert_eq!(
        vm.scene_captured(0),
        Err(SessionError::NoSceneCaptureRequest)
    );
    assert_eq!(vm.control().pc(), 0);
    let window = vm.pending_message_window().unwrap().0;
    vm.message_window_applied(window.id, false).unwrap();
    vm.step(|_| None).unwrap();
    assert_eq!(
        vm.message_window_applied(window.id, false),
        Err(SessionError::NoMessageWindowRequest)
    );
    assert_eq!(vm.control().pc(), 3);
    assert!(vm.pending_scene_capture().is_some());
}

use advhd_vm::*;

struct Host {
    capture: bool,
    available: bool,
    fail: bool,
    trace: Vec<&'static str>,
}
impl Default for Host {
    fn default() -> Self {
        Self {
            capture: true,
            available: true,
            fail: false,
            trace: vec![],
        }
    }
}
impl TransitionCompletionHost for Host {
    fn clear_transition_capture(&mut self) {
        self.trace.push("cleanup");
    }
    fn has_mos(&mut self) -> bool {
        self.trace.push("query");
        false
    }
    fn notify_mos(&mut self, _: bool) {
        self.trace.push("notify");
    }
    fn reset_special_layers(&mut self) {
        self.trace.push("reset");
    }
}
impl TransitionHost for Host {
    type Error = &'static str;
    fn prepare_transition_resources(&mut self) -> Result<(), Self::Error> {
        self.trace.push("prepare");
        Ok(())
    }
    fn capture_present(&self) -> bool {
        self.capture
    }
    fn effect_available(&self, _: u16) -> bool {
        self.available
    }
    fn select_transition(&mut self, _: u16, _: u8) -> Result<(), Self::Error> {
        if self.fail {
            return Err("backend initialization failed");
        }
        self.trace.push("select");
        Ok(())
    }
    fn clear_captured_layer(&mut self) {
        self.trace.push("clear-only");
    }
}
const SETTINGS: TransitionSettings = TransitionSettings {
    speed: 0,
    first_tick_cap: 16,
};
fn instruction(mode: u8, duration: f32, callback: bool) -> Vec<u8> {
    let mut bytes = vec![0x65, 0, 0, 0];
    bytes.extend(duration.to_le_bytes());
    bytes.extend(0f32.to_le_bytes());
    bytes.push(mode);
    if callback {
        bytes.push(b'x');
    }
    bytes.push(0);
    bytes
}
fn vm<'a, 'b>(program: &'a NativeProgram<'b>) -> NativeScriptVm<'a, 'b> {
    NativeScriptVm::new(NativeControlVm::new(program, vec![], 0).unwrap(), 2)
}

#[test]
fn original_registration_modes_and_callback_rejection() {
    for row in include_str!("../../../tests/compatibility/ws2-transition-registration-evidence.txt")
        .lines()
    {
        let v: Vec<i32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let bytes = instruction(v[0] as u8, 1.0, v[1] != 0);
        let program = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = vm(&program);
        let mut host = Host::default();
        let result = vm.step_transition(&mut host, SETTINGS);
        if v[1] != 0 {
            assert_eq!(&v[2..], &[1, 1, 0, 2]);
            assert!(matches!(
                result,
                Err(TransitionError::CallbackUnsupported { pc: 0 })
            ));
            assert_eq!(vm.location().pc, 0);
            assert!(host.trace.is_empty());
        } else {
            assert!(result.is_ok());
            let blocked = matches!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert_eq!(blocked, v[2] == 1, "{row}");
            if blocked {
                assert_eq!(v[3], 0);
                assert_eq!(v[4], i32::from(v[0] != 1));
            }
        }
    }
}

#[test]
fn native_matching_removes_normal_wait_before_notification_dispatch() {
    let mut observations = 0;
    for row in
        include_str!("../../../tests/compatibility/ws2-transition-match-evidence.txt").lines()
    {
        let v: Vec<i32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        // Incoming event 6, no callback, exact name; mode 1/2 use flag 0/1.
        if v[0] != 6 || v[2] != 0 || v[3] != 1 {
            continue;
        }
        assert_eq!(&v[4..], &[-1, 0, 0, 0]); // -1 despite match; list now empty
        let bytes = instruction(if v[1] == 0 { 1 } else { 2 }, 1.0, false);
        let program = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = vm(&program);
        let mut host = Host::default();
        vm.step_transition(&mut host, SETTINGS).unwrap();
        vm.advance_transition(16);
        vm.advance_transition(984);
        assert!(vm.consume_transition_completion(&mut host, true));
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)
        );
        assert_eq!(
            host.trace,
            ["prepare", "select", "reset", "query", "notify"]
        );
        observations += 1;
    }
    assert_eq!(observations, 2);
}

#[test]
fn clock_finish_is_not_wait_release_and_scene_adapter_cannot_bypass_wait() {
    let mut bytes = instruction(2, 1.0, false);
    bytes.extend([0x37, b'*', 0]);
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host::default();
    vm.step_transition(&mut host, SETTINGS).unwrap();
    assert!(!vm.consume_transition_completion(&mut host, true));
    let mut scene: SceneState<(), ()> = SceneState::default();
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForTransition
    );
    assert_eq!(
        vm.run(4, |_| None, |_| {}).stop,
        RunStop::WaitingForTransition
    );
    assert!(!vm.advance_transition(1000).completion_event); // first frame cap
    assert!(vm.advance_transition(984).completion_event);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTransition
    );
    assert!(vm.consume_transition_completion(&mut host, true));
    assert_eq!(
        host.trace,
        ["prepare", "select", "reset", "query", "notify"]
    );
    assert!(!vm.transition_active());
    assert!(!vm.consume_transition_completion(&mut host, true));
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert_eq!(vm.location().pc, bytes.len());
}

#[test]
fn async_completion_and_zero_duration_preserve_active_clock() {
    let mut bytes = instruction(0, 1.0, false);
    bytes.extend(instruction(0, 0.0, false));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host::default();
    vm.step_transition(&mut host, SETTINGS).unwrap();
    vm.step_transition(&mut host, SETTINGS).unwrap();
    vm.advance_transition(16);
    assert!(vm.advance_transition(984).completion_event);
    assert!(vm.consume_transition_completion(&mut host, true));
    assert_eq!(
        host.trace,
        [
            "prepare",
            "select",
            "prepare",
            "clear-only",
            "reset",
            "query",
            "notify"
        ]
    );
}

#[test]
fn scene_mosaic_runs_without_transition_wait_until_named_timer_finishes() {
    // CLAIRE_09@818A; original 463B2A/4990A0/515AF0 oracle records
    // the same 1500-tick clock as mode 2, but no event-6 wait registration.
    let mut bytes = vec![0x65, 25, 0, 0, 0, 0, 0xc0, 0x3f, 0, 0, 0, 0, 0, 0];
    // Original @8209/@8217 timer, after the independent layer-animation setup.
    bytes.extend(b"\x11timer01\0\0\0\0\xc0\x3f\x12timer01\0\x01\0");
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host::default();
    assert!(matches!(
        vm.step_transition(&mut host, SETTINGS).unwrap(),
        ScriptStepOutcome::TransitionDispatched {
            started: true,
            batch_end: true,
            ..
        }
    ));
    assert!(!vm.transition_wait_blocks_dispatch());
    let timer_settings = TimerSettings {
        speed: 0,
        fast: false,
    };
    for _ in 0..2 {
        vm.step_timer(
            |name| Ok::<_, ()>(name.iter().map(|&b| u16::from(b)).collect()),
            timer_settings,
        )
        .unwrap();
    }
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    for delta in [16, 734] {
        assert!(!vm.advance_transition(delta).completion_event);
        assert_eq!(vm.advance_timers(delta), 0);
    }
    assert_eq!(vm.transition_progress(), Some(0.5));
    assert!(vm.advance_transition(750).completion_event);
    assert_eq!(vm.advance_timers(750), 1);
    assert!(vm.consume_transition_completion(&mut host, true));
    // Transition completion must not substitute for the independent timer event.
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.consume_timer_events(), 1);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)
    );
}

#[test]
fn occupied_clock_missing_effect_and_backend_failure_do_not_fake_success() {
    let mut bytes = instruction(0, 1.0, false);
    bytes.extend(instruction(2, 20.0, false));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host::default();
    vm.step_transition(&mut host, SETTINGS).unwrap();
    assert!(matches!(
        vm.step_transition(&mut host, SETTINGS).unwrap(),
        ScriptStepOutcome::TransitionDispatched { started: false, .. }
    ));
    vm.advance_transition(16);
    assert!(vm.advance_transition(984).completion_event); // original clock, not replacement
    vm.consume_transition_completion(&mut host, false);
    for (available, fail) in [(false, false), (true, true)] {
        let bytes = instruction(2, 1.0, false);
        let program = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        let mut host = Host {
            available,
            fail,
            ..Host::default()
        };
        let result = vm.step_transition(&mut host, SETTINGS);
        if fail {
            assert!(matches!(result, Err(TransitionError::Host(_))));
            assert_eq!(vm.location().pc, 0);
            assert!(!vm.transition_active());
        } else {
            result.unwrap();
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert!(!vm.advance_transition(u32::MAX).completion_event);
            assert!(!vm.consume_transition_completion(&mut host, true));
        }
    }
}

#[test]
fn absent_capture_advances_without_ending_batch_or_waiting() {
    let bytes = instruction(2, 1.0, false);
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host {
        capture: false,
        ..Host::default()
    };
    assert!(matches!(
        vm.step_transition(&mut host, SETTINGS).unwrap(),
        ScriptStepOutcome::TransitionDispatched {
            batch_end: false,
            started: false,
            ..
        }
    ));
    assert_eq!(host.trace, ["prepare"]);
    assert!(!vm.transition_active());
}

#[test]
fn queued_completion_releases_later_wait_without_cancelling_new_clock() {
    let mut bytes = instruction(0, 1.0, false);
    bytes.extend(instruction(2, 20.0, false));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = vm(&program);
    let mut host = Host::default();
    vm.step_transition(&mut host, SETTINGS).unwrap();
    vm.advance_transition(16);
    assert!(vm.advance_transition(984).completion_event);
    // Native matching uses the event name, not a newly invented per-clock ID.
    vm.step_transition(&mut host, SETTINGS).unwrap();
    assert!(vm.consume_transition_completion(&mut host, false));
    assert!(!vm.advance_transition(16).completion_event);
    assert!(vm.advance_transition(19984).completion_event);
    assert!(vm.consume_transition_completion(&mut host, false));
    assert!(!host.trace.contains(&"cleanup"));
}

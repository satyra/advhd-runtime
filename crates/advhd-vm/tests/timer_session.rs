use advhd_vm::*;
const SETTINGS: TimerSettings = TimerSettings {
    speed: 0,
    fast: false,
};
fn resolve(name: &[u8]) -> Result<Vec<u16>, &'static str> {
    Ok(name.iter().map(|&b| u16::from(b)).collect())
}
fn create(name: u8, config: u8, value: f32) -> Vec<u8> {
    let mut bytes = vec![0x11, name, 0, config];
    bytes.extend(value.to_le_bytes());
    bytes
}
fn wait(name: u8, mode: u8, callback: bool) -> Vec<u8> {
    let mut bytes = vec![0x12, name, 0, mode];
    if callback {
        bytes.push(b'c');
    }
    bytes.push(0);
    bytes
}
fn vm<'a, 'b>(p: &'a NativeProgram<'b>) -> NativeScriptVm<'a, 'b> {
    NativeScriptVm::new(
        NativeControlVm::with_numbers(p, vec![], vec![0.5], 0).unwrap(),
        4,
    )
}

#[test]
fn timer_wait_policy_matches_native_handler_cases() {
    for row in include_str!("../../../tests/compatibility/ws2-timer-wait-evidence.txt").lines() {
        let v: Vec<i64> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let mut bytes = create(b't', 0, 1.0);
        bytes.extend(wait(b't', v[0] as u8, v[3] != 0));
        let p = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm = vm(&p);
        vm.step_timer(resolve, SETTINGS).unwrap();
        let pc = vm.location().pc;
        let result = vm.step_timer(
            resolve,
            TimerSettings {
                speed: v[1] as i32,
                fast: v[2] != 0,
            },
        );
        if v[3] != 0 && v[0] != 255 {
            assert!(matches!(
                result,
                Err(TimerError::CallbackUnsupported { .. })
            ));
            assert_eq!(vm.location().pc, pc);
            assert_eq!(vm.timers().get(&[116]).unwrap().duration_ticks, 1000);
            assert_eq!(&v[5..], &[1, 1, 0, 2]);
        } else {
            result.unwrap();
            let duration = if v[4] == -1 {
                1000
            } else {
                (1000.0 * f32::from_bits(v[4] as u32)) as u32
            };
            assert_eq!(
                vm.timers().get(&[116]).unwrap().duration_ticks,
                duration,
                "{row}"
            );
            let blocked = matches!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTimer
            );
            assert_eq!(blocked, v[5] != 0, "{row}");
        }
    }
}

#[test]
fn expiration_requires_event_consumption_and_cannot_be_bypassed() {
    let mut bytes = create(b't', 0x80, 0.75); // index truncates to zero -> 0.5 seconds
    bytes.extend(wait(b't', 0, false));
    bytes.extend([0x37, b'*', 0]);
    let p = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = vm(&p);
    vm.step_timer(resolve, SETTINGS).unwrap();
    assert_eq!(vm.timers().get(&[116]).unwrap().duration_ticks, 500);
    vm.step_timer(resolve, SETTINGS).unwrap();
    let mut scene: SceneState<(), ()> = Default::default();
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.run(5, |_| None, |_| {}).stop, RunStop::WaitingForTimer);
    assert_eq!(vm.advance_timers(499), 0);
    assert_eq!(vm.consume_timer_events(), 0);
    assert_eq!(vm.advance_timers(1), 1);
    assert!(vm.timers().get(&[116]).is_none());
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.consume_timer_events(), 1);
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert_eq!(vm.location().pc, bytes.len());
    assert_eq!(vm.advance_timers(1000), 0);
    assert_eq!(vm.consume_timer_events(), 0);
}

#[test]
fn unrelated_timer_event_leaves_named_wait_pending() {
    let mut bytes = create(b'a', 0, 1.0);
    bytes.extend(create(b'b', 0, 3.0));
    bytes.extend(wait(b'b', 1, false));
    let p = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = vm(&p);
    for _ in 0..3 {
        vm.step_timer(resolve, SETTINGS).unwrap();
    }
    assert_eq!(vm.advance_timers(1000), 1);
    assert_eq!(vm.consume_timer_events(), 1);
    assert!(vm.has_pending_timer_wait());
    assert_eq!(vm.advance_timers(2000), 1);
    assert_eq!(vm.consume_timer_events(), 1);
    assert!(!vm.has_pending_timer_wait());
}

#[test]
fn queued_old_name_completion_can_release_later_registration() {
    let mut bytes = create(b't', 0, 0.0);
    bytes.extend(create(b't', 0, 10.0));
    bytes.extend(wait(b't', 1, false));
    let p = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = vm(&p);
    vm.step_timer(resolve, SETTINGS).unwrap();
    assert_eq!(vm.advance_timers(0), 1);
    vm.step_timer(resolve, SETTINGS).unwrap();
    vm.step_timer(resolve, SETTINGS).unwrap();
    vm.consume_timer_events();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)
    );
    assert_eq!(vm.timers().get(&[116]).unwrap().duration_ticks, 10000);
}

#[test]
fn invalid_duration_names_and_missing_targets_are_explicit() {
    for value in [f32::NAN, f32::INFINITY, -1.0] {
        let bytes = create(b't', 0, value);
        let p = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm = vm(&p);
        assert!(matches!(
            vm.step_timer(resolve, SETTINGS),
            Err(TimerError::UnsupportedDuration { .. })
        ));
        assert_eq!(vm.location().pc, 0);
        assert!(vm.timers().iter().next().is_none());
    }
    let bytes = create(b't', 0x80, 12.0);
    let p = NativeProgram::decode(&bytes, 8).unwrap();
    let mut indirect_vm = vm(&p);
    assert!(matches!(
        indirect_vm.step_timer(resolve, SETTINGS),
        Err(TimerError::Session(_))
    ));
    for mode in [0, 255] {
        let bytes = wait(b't', mode, false);
        let p = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm = vm(&p);
        if mode == 0 {
            assert!(matches!(
                vm.step_timer(resolve, SETTINGS),
                Err(TimerError::MissingTimer { .. })
            ));
        } else {
            vm.step_timer(resolve, SETTINGS).unwrap();
            assert_eq!(vm.location().pc, bytes.len());
        }
    }
    let bytes = create(b't', 0, 1.0);
    let p = NativeProgram::decode(&bytes, 8).unwrap();
    let mut vm = vm(&p);
    assert!(matches!(
        vm.step_timer(|_| Err("name conversion failed"), SETTINGS),
        Err(TimerError::Name(_))
    ));
    assert_eq!(vm.location().pc, 0);
}

#[test]
fn native_type_two_match_removes_wait_without_selected_cleanup() {
    let mut observed = 0;
    for row in include_str!("../../../tests/compatibility/ws2-timer-match-evidence.txt").lines() {
        let v: Vec<i32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        if v[0] == 2 && v[2] == 0 && v[3] == 1 {
            assert_eq!(&v[4..], &[-1, 0, 0, 0]);
            observed += 1;
        }
    }
    assert_eq!(observed, 2);
}

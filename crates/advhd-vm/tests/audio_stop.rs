use advhd_vm::*;
#[derive(Default)]
struct Host {
    calls: Vec<(Vec<u16>, AudioStop)>,
    fail: bool,
    exact: Vec<(Vec<u16>, u32)>,
}
impl AudioStopHost for Host {
    type Error = ();
    fn decode_stop_pattern(&mut self, b: &[u8]) -> Result<Vec<u16>, ()> {
        Ok(b.iter().map(|&b| b as u16).collect())
    }
    fn fade_exact_slot(&mut self, slot: &[u16], ticks: u32) -> Result<(), ()> {
        if self.fail {
            return Err(());
        }
        self.exact.push((slot.to_vec(), ticks));
        Ok(())
    }

    fn stop_literal_matches(&mut self, p: &[u16], r: AudioStop) -> Result<(), ()> {
        if self.fail {
            return Err(());
        }
        self.calls.push((p.to_vec(), r));
        Ok(())
    }
}
#[test]
fn original_handler_dispatch_and_atomic_errors() {
    for (seconds, expected) in [
        (-1.0, AudioStop::Immediate),
        (0.0, AudioStop::Immediate),
        (0.0001, AudioStop::Fade { ticks: 0 }),
        (0.001, AudioStop::Fade { ticks: 1 }),
        (0.123, AudioStop::Fade { ticks: 123 }),
        (0.5, AudioStop::Fade { ticks: 500 }),
    ] {
        let mut code = b"\x29se01\0".to_vec();
        code.extend(f32::to_le_bytes(seconds));
        let program = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        let mut host = Host {
            fail: true,
            ..Default::default()
        };
        let limits = StringLimits {
            max_expansions: 16,
            max_units: 100,
        };
        assert!(matches!(
            vm.step_audio_stop(&mut host, limits),
            Err(AudioStopError::Host(()))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert!(host.calls.is_empty());
        host.fail = false;
        vm.step_audio_stop(&mut host, limits).unwrap();
        assert_eq!(
            host.calls,
            vec![("se01".encode_utf16().collect(), expected)]
        );
        assert_eq!(vm.control().pc(), code.len());
    }
}
#[test]
fn unknown_patterns_and_nonfinite_time_do_not_dispatch() {
    for (pattern, seconds) in [
        ("se.*", 0.5),
        ("se01", f32::NAN),
        ("se01", f32::INFINITY),
        ("se01", f32::MAX),
    ] {
        let mut code = vec![0x29];
        code.extend(pattern.as_bytes());
        code.push(0);
        code.extend(seconds.to_le_bytes());
        let program = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        let mut host = Host::default();
        assert!(vm
            .step_audio_stop(
                &mut host,
                StringLimits {
                    max_expansions: 16,
                    max_units: 100
                }
            )
            .is_err());
        assert!(host.calls.is_empty());
        assert_eq!(vm.control().pc(), 0);
    }
}

#[test]
fn bgm_stop_uses_pattern_at_zero_and_exact_slot_for_fade() {
    for seconds in [0.0_f32, -0.0, 0.0001, 0.5, -1.0] {
        let mut code = b"\x1fbgm01\0".to_vec();
        code.extend(seconds.to_le_bytes());
        let program = NativeProgram::decode(&code, 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = Host::default();
        let result = vm.step_audio_stop(
            &mut host,
            StringLimits {
                max_expansions: 1,
                max_units: 32,
            },
        );
        let slot: Vec<_> = "bgm01".encode_utf16().collect();
        if seconds < 0.0 {
            assert!(matches!(
                result,
                Err(AudioStopError::UnsupportedTime { .. })
            ));
            assert_eq!(vm.control().pc(), 0);
            assert!(host.exact.is_empty() && host.calls.is_empty());
        } else {
            assert!(matches!(
                result.unwrap(),
                ScriptStepOutcome::Control(StepOutcome::Advanced { opcode: 0x1f, .. })
            ));
            assert_eq!(vm.control().pc(), code.len());
            if seconds == 0.0 {
                assert_eq!(host.calls, [(slot, AudioStop::Immediate)]);
                assert!(host.exact.is_empty());
            } else {
                assert_eq!(host.exact, [(slot, if seconds == 0.5 { 500 } else { 0 })]);
                assert!(host.calls.is_empty());
            }
        }
    }
}

#[test]
fn replay_star_fades_all_sounds_but_bgm_fade_keeps_exact_star_name() {
    // Original REPLAY_EXE 0x3A and 0x41, including their 0.5-second operand.
    let code = [0x29, b'*', 0, 0, 0, 0, 0x3f, 0x1f, b'*', 0, 0, 0, 0, 0x3f];
    let program = NativeProgram::decode(&code, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
    let limits = StringLimits {
        max_expansions: 1,
        max_units: 32,
    };
    let mut host = Host {
        fail: true,
        ..Default::default()
    };
    assert!(matches!(
        vm.step_audio_stop(&mut host, limits),
        Err(AudioStopError::Host(()))
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(host.calls.is_empty() && host.exact.is_empty());
    host.fail = false;
    vm.step_audio_stop(&mut host, limits).unwrap();
    assert_eq!(host.calls, [(vec![], AudioStop::Fade { ticks: 500 })]);
    assert!(host.exact.is_empty());
    assert_eq!(vm.control().pc(), 7);
    host.fail = true;
    assert!(matches!(
        vm.step_audio_stop(&mut host, limits),
        Err(AudioStopError::Host(()))
    ));
    assert_eq!(vm.control().pc(), 7);
    assert!(host.exact.is_empty());
    host.fail = false;
    vm.step_audio_stop(&mut host, limits).unwrap();
    assert_eq!(host.exact, [(vec![u16::from(b'*')], 500)]);
    assert_eq!(host.calls.len(), 1);
    assert_eq!(vm.control().pc(), code.len());
}

use advhd_vm::*;
#[derive(Default)]
struct Host {
    calls: Vec<(Vec<u16>, AudioStop)>,
    fail: bool,
}
impl AudioStopHost for Host {
    type Error = ();
    fn decode_stop_pattern(&mut self, b: &[u8]) -> Result<Vec<u16>, ()> {
        Ok(b.iter().map(|&b| b as u16).collect())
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

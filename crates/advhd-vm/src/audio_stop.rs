use crate::{
    NamedStringError, NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, StringLimits,
    StringMode,
};
use advhd_script::native_audio::AudioStopParameters;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStop {
    Immediate,
    Fade { ticks: u32 },
}
/// Explicit audio ownership boundary. This method must process all literal
/// substring matches, detach their name mappings, and retain in-flight fades.
/// Missing matches are a native no-op. Errors must not mutate host state.
/// Fade ticks=0 still detaches names, but does NOT stop/fade device voices.
pub trait AudioStopHost {
    type Error;
    fn decode_stop_pattern(&mut self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    /// Detach one exact slot, retaining its voice through the requested fade.
    fn fade_exact_slot(&mut self, slot: &[u16], ticks: u32) -> Result<(), Self::Error>;

    fn stop_literal_matches(
        &mut self,
        pattern: &[u16],
        request: AudioStop,
    ) -> Result<(), Self::Error>;
}
#[derive(Debug)]
pub enum AudioStopError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    NotAudioStop { pc: usize },
    UnsupportedPattern { pc: usize },
    UnsupportedTime { pc: usize, bits: u32 },
}
impl NativeScriptVm<'_, '_> {
    pub fn step_audio_stop<H: AudioStopHost>(
        &mut self,
        host: &mut H,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, AudioStopError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(AudioStopError::Session)?;
        self.step_audio_stop_with_voice_key(host, limits, None)
    }

    /// Opcode 2E uses the original game's configured voice-name pattern.
    pub fn step_audio_stop_with_voice_key<H: AudioStopHost>(
        &mut self,
        host: &mut H,
        limits: StringLimits,
        voice_key: Option<&[u8]>,
    ) -> Result<ScriptStepOutcome, AudioStopError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(AudioStopError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(AudioStopError::Session);
        }
        let pc = self.control.pc;
        if !matches!(self.location().opcode, Some(0x1f | 0x29 | 0x2e)) {
            return Err(AudioStopError::NotAudioStop { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| AudioStopError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = if i.opcode == 0x2e {
            AudioStopParameters {
                pattern: voice_key.ok_or(AudioStopError::NotAudioStop { pc })?,
                seconds: 0.0,
            }
        } else {
            AudioStopParameters::parse(i.operands).expect("validated audio stop layout")
        };
        let decoded = host
            .decode_stop_pattern(p.pattern)
            .map_err(AudioStopError::Host)?;
        let pattern = if i.opcode == 0x29 {
            self.named_strings
                .resolve(&decoded, StringMode::Expanded, limits)
                .map_err(AudioStopError::Name)?
        } else {
            decoded
        };
        if !p.seconds.is_finite() || (i.opcode == 0x1f && p.seconds < 0.0) {
            return Err(AudioStopError::UnsupportedTime {
                pc,
                bits: p.seconds.to_bits(),
            });
        }
        let request = if p.seconds > 0.0 {
            let ticks = p.seconds * 1000.0;
            if ticks >= 2147483648.0 {
                return Err(AudioStopError::UnsupportedTime {
                    pc,
                    bits: p.seconds.to_bits(),
                });
            }
            AudioStop::Fade {
                ticks: ticks as u32,
            }
        } else {
            AudioStop::Immediate
        };
        // 4EBC10 has a separate match-all path for exactly "*". Both
        // 1F and 29 use it for immediate stops. Other regexes stay explicit.
        let pattern = if matches!(i.opcode, 0x1f | 0x29)
            && request == AudioStop::Immediate
            && pattern == [u16::from(b'*')]
        {
            &[]
        } else {
            if pattern
                .iter()
                .any(|&c| c > 127 || b".\\^$*+?()[]{}|".contains(&(c as u8)))
            {
                return Err(AudioStopError::UnsupportedPattern { pc });
            }
            pattern.as_slice()
        };
        match (i.opcode, request) {
            (0x1f, AudioStop::Fade { ticks }) => host.fade_exact_slot(pattern, ticks),
            _ => host.stop_literal_matches(pattern, request),
        }
        .map_err(AudioStopError::Host)?;
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: i.opcode,
        }))
    }
}

#[cfg(test)]
mod voice_key_tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};

    struct Host {
        decoded: Vec<Vec<u8>>,
        active: Vec<&'static str>,
        stopped: Vec<&'static str>,
    }
    impl AudioStopHost for Host {
        type Error = ();
        fn decode_stop_pattern(&mut self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
            self.decoded.push(bytes.to_vec());
            Ok(bytes.iter().map(|&byte| u16::from(byte)).collect())
        }
        fn fade_exact_slot(&mut self, _slot: &[u16], _ticks: u32) -> Result<(), ()> {
            panic!("2E must use immediate pattern dispatch")
        }
        fn stop_literal_matches(&mut self, pattern: &[u16], request: AudioStop) -> Result<(), ()> {
            assert_eq!(request, AudioStop::Immediate);
            let pattern = String::from_utf16(pattern).unwrap();
            self.stopped.extend(
                self.active
                    .iter()
                    .copied()
                    .filter(|slot| slot.contains(&pattern)),
            );
            self.active.retain(|slot| !slot.contains(&pattern));
            Ok(())
        }
    }
    fn host() -> Host {
        Host {
            decoded: vec![],
            active: vec!["char01", "prefix-char02", "voice01", "bgm01"],
            stopped: vec![],
        }
    }
    fn limits() -> StringLimits {
        StringLimits {
            max_expansions: 4,
            max_units: 64,
        }
    }

    #[test]
    fn immediate_star_stops_every_named_slot() {
        for opcode in [0x1f, 0x29] {
            let bytes = [opcode, b'*', 0, 0, 0, 0, 0];
            let program = NativeProgram::decode(&bytes, 1).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut host = host();
            let previous = host.active.clone();
            vm.step_audio_stop(&mut host, limits()).unwrap();
            assert_eq!(vm.control().pc(), bytes.len());
            assert_eq!(host.stopped, previous);
            assert!(host.active.is_empty());
        }
    }

    #[test]
    fn opcode_2e_stops_all_matches_of_configured_voice_key() {
        let program = NativeProgram::decode(&[0x2e], 1).unwrap();
        for (key, stopped, active) in [
            (
                b"char".as_slice(),
                vec!["char01", "prefix-char02"],
                vec!["voice01", "bgm01"],
            ),
            (
                b"voice".as_slice(),
                vec!["voice01"],
                vec!["char01", "prefix-char02", "bgm01"],
            ),
        ] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut host = host();
            assert!(matches!(
                vm.step_audio_stop_with_voice_key(&mut host, limits(), Some(key))
                    .unwrap(),
                ScriptStepOutcome::Control(StepOutcome::Advanced {
                    from: 0,
                    to: 1,
                    opcode: 0x2e
                })
            ));
            assert_eq!(host.decoded, [key]);
            assert_eq!(host.stopped, stopped);
            assert_eq!(host.active, active);
            assert_eq!(vm.control().pc(), 1);
        }
    }
    #[test]
    fn opcode_2e_missing_voice_key_rejects_without_advancing_or_host_work() {
        let program = NativeProgram::decode(&[0x2e], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = host();
        let active = host.active.clone();
        assert!(matches!(
            vm.step_audio_stop_with_voice_key(&mut host, limits(), None),
            Err(AudioStopError::NotAudioStop { pc: 0 })
        ));
        assert_eq!(vm.control().pc(), 0);
        assert!(host.decoded.is_empty() && host.stopped.is_empty());
        assert_eq!(host.active, active);
    }
    #[test]
    fn opcode_2e_entry_during_window_wait_does_not_decode_or_stop() {
        let program = NativeProgram::decode(&[0x16, 0, 0, 0x2e], 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        vm.step(|_| None).unwrap();
        let mut host = host();
        let active = host.active.clone();
        assert!(matches!(
            vm.step_audio_stop_with_voice_key(&mut host, limits(), Some(b"char"))
                .unwrap(),
            ScriptStepOutcome::WaitingForMessageWindow(_)
        ));
        assert_eq!(vm.control().pc(), 0);
        assert!(host.decoded.is_empty() && host.stopped.is_empty());
        assert_eq!(host.active, active);
    }
}

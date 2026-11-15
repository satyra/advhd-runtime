use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use advhd_script::native_audio::AudioVolumeParameters;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioVolumeKind {
    Bgm,
    Sound,
}

/// Nonwaiting 20/2A with an explicit nonnegative level. A host must apply the
/// request to the existing exact slot without replacing or stopping its voice.
pub trait AudioVolumeHost {
    type Error;
    fn decode_volume_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    fn volume_configuration(
        &mut self,
        kind: AudioVolumeKind,
        slot: &[u16],
    ) -> Result<i32, Self::Error>;
    fn set_audio_volume(
        &mut self,
        kind: AudioVolumeKind,
        slot: &[u16],
        base_volume: u16,
        fade_ticks: u32,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum AudioVolumeError<E> {
    Session(SessionError),
    Host(E),
    NotAudioVolume { pc: usize },
    UnsupportedLevel { pc: usize, value: i16 },
    UnsupportedTime { pc: usize, bits: u32 },
    UnsupportedConfiguration { pc: usize, value: i32 },
}

pub(crate) fn validate_audio_volume<E>(
    parameters: &AudioVolumeParameters<'_>,
    pc: usize,
) -> Result<u32, AudioVolumeError<E>> {
    if !(0..=10).contains(&parameters.level) {
        return Err(AudioVolumeError::UnsupportedLevel {
            pc,
            value: parameters.level,
        });
    }
    let milliseconds = parameters.seconds * 1000.0;
    if !(0.0..2147483648.0).contains(&milliseconds) {
        return Err(AudioVolumeError::UnsupportedTime {
            pc,
            bits: parameters.seconds.to_bits(),
        });
    }
    Ok(milliseconds as u32)
}

impl NativeScriptVm<'_, '_> {
    pub fn step_audio_volume<H: AudioVolumeHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, AudioVolumeError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(AudioVolumeError::Session)?;
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        let from = self.control.pc;
        let kind = match self.location().opcode {
            Some(0x20) => AudioVolumeKind::Bgm,
            Some(0x2a) => AudioVolumeKind::Sound,
            _ => return Err(AudioVolumeError::NotAudioVolume { pc: from }),
        };
        let index = self
            .control
            .program
            .index(from)
            .map_err(|error| AudioVolumeError::Session(SessionError::Control(error)))?;
        let instruction = self.control.program.instructions[index];
        let parameters =
            AudioVolumeParameters::parse(instruction.operands).expect("validated 20/2A layout");
        let fade_ticks = validate_audio_volume(&parameters, from)?;
        let slot = host
            .decode_volume_slot(parameters.slot)
            .map_err(AudioVolumeError::Host)?;
        let config = host
            .volume_configuration(kind, &slot)
            .map_err(AudioVolumeError::Host)?;
        if !(0..=1000).contains(&config) {
            return Err(AudioVolumeError::UnsupportedConfiguration {
                pc: from,
                value: config,
            });
        }
        let base_volume = (f64::from(config) / 10.0 * f64::from(parameters.level)) as u16;
        host.set_audio_volume(kind, &slot, base_volume, fade_ticks)
            .map_err(AudioVolumeError::Host)?;
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: instruction.opcode,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram, RuntimeRequirement};

    #[derive(Default)]
    struct Host {
        config: i32,
        changes: Vec<(AudioVolumeKind, String, u16, u32)>,
        reject: bool,
    }

    impl AudioVolumeHost for Host {
        type Error = ();

        fn decode_volume_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
            Ok(bytes.iter().copied().map(u16::from).collect())
        }

        fn volume_configuration(&mut self, _: AudioVolumeKind, _: &[u16]) -> Result<i32, ()> {
            Ok(self.config)
        }

        fn set_audio_volume(
            &mut self,
            kind: AudioVolumeKind,
            slot: &[u16],
            volume: u16,
            ticks: u32,
        ) -> Result<(), ()> {
            if self.reject {
                return Err(());
            }
            self.changes
                .push((kind, String::from_utf16(slot).unwrap(), volume, ticks));
            Ok(())
        }
    }

    #[test]
    fn original_iyo_02_volume_changes_step_without_waiting() {
        // IYO_02 @ FFF2, 10030, 1006E. Original 45AFF0 and 4EC450 observations.
        let bytes =
            b"\x2ase01\0\0\0\x80\x3f\x06\0\x2ase01\0\0\0\x80\x3f\x04\0\x2ase01\0\0\0\x80\x3f\x02\0";
        let program = NativeProgram::decode(bytes, 3).unwrap();
        for (config, expected) in [(1000, [600, 400, 200]), (333, [199, 133, 66])] {
            let control = NativeControlVm::new(&program, vec![], 0).unwrap();
            let mut vm = NativeScriptVm::new(control, 1);
            let mut host = Host {
                config,
                ..Host::default()
            };
            for from in [0, 12, 24] {
                assert_eq!(
                    vm.step_audio_volume(&mut host).unwrap(),
                    ScriptStepOutcome::Control(StepOutcome::Advanced {
                        from,
                        to: from + 12,
                        opcode: 0x2a,
                    })
                );
            }
            assert_eq!(
                host.changes,
                expected.map(|base| (AudioVolumeKind::Sound, "se01".into(), base, 1000))
            );
        }
    }

    #[test]
    fn original_iyo_07_bgm_volume_changes_step_without_waiting() {
        // IYO_07 @ 95F, B79. Original 459C80 and 4EB5B0 observations.
        let bytes = b"\x20bgm01\0\0\0\0\x3f\0\0\x20bgm01\0\0\0\0\x3f\x0a\0";
        let program = NativeProgram::decode(bytes, 2).unwrap();
        let control = NativeControlVm::new(&program, vec![], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 1);
        let mut host = Host {
            config: 1000,
            ..Host::default()
        };
        for from in [0, 13] {
            assert_eq!(
                vm.step_audio_volume(&mut host).unwrap(),
                ScriptStepOutcome::Control(StepOutcome::Advanced {
                    from,
                    to: from + 13,
                    opcode: 0x20,
                })
            );
        }
        assert_eq!(
            host.changes,
            [0, 1000].map(|base| (AudioVolumeKind::Bgm, "bgm01".into(), base, 500))
        );
    }

    #[test]
    fn rejected_volume_requests_keep_the_instruction_pending() {
        let mut bytes = *b"\x2ase01\0\0\0\x80\x3f\xff\xff";
        let mut host = Host {
            config: 1000,
            reject: true,
            ..Host::default()
        };
        let unsupported = NativeProgram::decode(&bytes, 1).unwrap();
        assert_eq!(
            unsupported
                .runtime_requirements()
                .next()
                .unwrap()
                .requirement,
            RuntimeRequirement::UnsupportedAudioVolumeParameters
        );
        let control = NativeControlVm::new(&unsupported, vec![], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 1);
        assert!(matches!(
            vm.step_audio_volume(&mut host),
            Err(AudioVolumeError::UnsupportedLevel { pc: 0, value: -1 })
        ));
        assert_eq!(vm.control().pc(), 0);
        bytes[10..].copy_from_slice(&6_i16.to_le_bytes());
        let program = NativeProgram::decode(&bytes, 1).unwrap();
        let control = NativeControlVm::new(&program, vec![], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 1);
        assert!(matches!(
            vm.step_audio_volume(&mut host),
            Err(AudioVolumeError::Host(()))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert!(host.changes.is_empty());
    }

    #[test]
    fn nonfinite_volume_time_is_outside_static_and_dispatch_support() {
        let mut bytes = *b"\x2ase01\0\0\0\x80\x3f\x06\0";
        bytes[6..10].copy_from_slice(&f32::NAN.to_le_bytes());
        let program = NativeProgram::decode(&bytes, 1).unwrap();
        assert_eq!(
            program.runtime_requirements().next().unwrap().requirement,
            RuntimeRequirement::UnsupportedAudioVolumeParameters
        );
        let control = NativeControlVm::new(&program, vec![], 0).unwrap();
        let mut vm = NativeScriptVm::new(control, 1);
        let mut host = Host {
            config: 1000,
            ..Host::default()
        };
        assert!(matches!(
            vm.step_audio_volume(&mut host),
            Err(AudioVolumeError::UnsupportedTime { pc: 0, .. })
        ));
        assert_eq!(vm.control().pc(), 0);
        assert!(host.changes.is_empty());
    }
}

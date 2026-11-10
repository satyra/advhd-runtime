use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use advhd_script::native_text::SpeakerParameters;

/// Game configuration / text-component adapter, not a platform API.
pub trait SpeakerHost {
    type Error;
    fn translation_enabled(&self) -> bool;
    /// Resolve the configured name component, clear its text objects, and invoke
    /// nameWindowVisible(false), in that order. Failure must not commit changes.
    /// A missing component follows the native no-op lookup, but must still invoke
    /// the visibility callback. There is deliberately no default implementation.
    fn clear_name_component_and_hide(&mut self) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum SpeakerError<E> {
    Session(SessionError),
    NotSpeaker { pc: usize },
    Unsupported { pc: usize },
    Host(E),
}
impl NativeScriptVm<'_, '_> {
    pub fn speaker_name(&self) -> &[u16] {
        &self.speaker_name
    }

    /// Verified empty-name, untranslated branch with an immediately following
    /// 14 or 16. Native 455EC0 lookahead returns false in these cases (16 exits
    /// at 456012 without inspecting text). More general
    /// lookahead (including another 15 before 14) remains unsupported.
    pub fn step_speaker<H: SpeakerHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, SpeakerError<H::Error>> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(SpeakerError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x15) {
            return Err(SpeakerError::NotSpeaker { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| SpeakerError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = SpeakerParameters::parse(i.operands).expect("validated 15 layout");
        if !p.name.is_empty()
            || host.translation_enabled()
            || !matches!(
                self.control
                    .program
                    .instructions
                    .get(index + 1)
                    .map(|i| i.opcode),
                Some(0x14 | 0x16)
            )
        {
            return Err(SpeakerError::Unsupported { pc });
        }
        host.clear_name_component_and_hide()
            .map_err(SpeakerError::Host)?;
        self.speaker_name.clear();
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: 0x15,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    struct Host {
        fail: bool,
        translated: bool,
        calls: usize,
    }
    impl SpeakerHost for Host {
        type Error = ();
        fn translation_enabled(&self) -> bool {
            self.translated
        }
        fn clear_name_component_and_hide(&mut self) -> Result<(), ()> {
            if self.fail {
                return Err(());
            }
            self.calls += 1;
            Ok(())
        }
    }
    #[test]
    fn empty_name_commits_only_after_required_host_work() {
        let b = [0x15, 0, 255, 0x14, 0, 0, 0, 0, 0, 0, 0];
        let program = NativeProgram::decode(&b, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        vm.speaker_name = vec![65];
        let mut h = Host {
            fail: true,
            translated: false,
            calls: 0,
        };
        assert!(matches!(
            vm.step_speaker(&mut h),
            Err(SpeakerError::Host(()))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(vm.speaker_name(), &[65]);
        h.fail = false;
        vm.step_speaker(&mut h).unwrap();
        assert_eq!(vm.control().pc(), 3);
        assert!(vm.speaker_name().is_empty());
        assert_eq!(h.calls, 1);
    }
    #[test]
    fn unsupported_name_lookahead_and_translation_do_not_call_host() {
        for (b, translated) in [
            (vec![0x15, b'A', 0, 0, 0x14, 0, 0, 0, 0, 0, 0, 0], false),
            (vec![0x15, 0, 0, 0x15, 0, 0], false),
            (vec![0x15, 0, 0, 0x14, 0, 0, 0, 0, 0, 0, 0], true),
        ] {
            let p = NativeProgram::decode(&b, 10).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
            let mut h = Host {
                fail: false,
                translated,
                calls: 0,
            };
            assert!(matches!(
                vm.step_speaker(&mut h),
                Err(SpeakerError::Unsupported { pc: 0 })
            ));
            assert_eq!(vm.control().pc(), 0);
            assert_eq!(h.calls, 0);
        }
    }
    #[test]
    fn empty_name_before_window_close_clears_and_preserves_window_instruction() {
        let p = NativeProgram::decode(&[0x15, 0, 0, 0x16, 0, 0], 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.speaker_name = vec![65];
        let mut h = Host {
            fail: false,
            translated: false,
            calls: 0,
        };
        vm.step_speaker(&mut h).unwrap();
        assert_eq!(vm.control().pc(), 3);
        assert_eq!(vm.location().opcode, Some(0x16));
        assert!(vm.speaker_name().is_empty());
        assert_eq!(h.calls, 1);
    }
    #[test]
    fn pending_window_prevents_speaker_side_effects() {
        let b = [0x16, 0, 0, 0x15, 0, 0, 0x14, 0, 0, 0, 0, 0, 0, 0];
        let p = NativeProgram::decode(&b, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.step(|_| None).unwrap();
        let mut h = Host {
            fail: false,
            translated: false,
            calls: 0,
        };
        assert!(matches!(
            vm.step_speaker(&mut h).unwrap(),
            ScriptStepOutcome::WaitingForMessageWindow(_)
        ));
        assert_eq!(h.calls, 0);
        assert_eq!(vm.control().pc(), 0);
    }
}

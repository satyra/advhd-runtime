use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};

/// Opcode 66 / native 463CC0: resolve using getGraphicsArcFileName with the
/// `%Transition%` key, then load into the transition object's secondary mask
/// (490D00 flag=1, component+224). Commit replacement only on successful load.
pub trait TransitionMaskHost {
    type Error;
    fn load_transition_mask(&mut self, resource: &[u8]) -> Result<(), Self::Error>;
}
#[derive(Debug)]
pub enum TransitionMaskError<E> {
    Session(SessionError),
    NotMask { pc: usize },
    Host(E),
}
impl NativeScriptVm<'_, '_> {
    pub fn step_transition_mask<H: TransitionMaskHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, TransitionMaskError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(TransitionMaskError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(TransitionMaskError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x66) {
            return Err(TransitionMaskError::NotMask { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| TransitionMaskError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        host.load_transition_mask(&i.operands[..i.operands.len() - 1])
            .map_err(TransitionMaskError::Host)?;
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: 0x66,
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    struct Host {
        fail: bool,
        loaded: Vec<u8>,
    }
    impl TransitionMaskHost for Host {
        type Error = ();
        fn load_transition_mask(&mut self, resource: &[u8]) -> Result<(), ()> {
            if self.fail {
                return Err(());
            }
            self.loaded = resource.to_vec();
            Ok(())
        }
    }
    #[test]
    fn failed_mask_load_does_not_advance_and_retry_replaces_resource() {
        let p = NativeProgram::decode(b"\x66mask.png\0", 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        let mut h = Host {
            fail: true,
            loaded: b"old".to_vec(),
        };
        assert!(matches!(
            vm.step_transition_mask(&mut h),
            Err(TransitionMaskError::Host(()))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(h.loaded, b"old");
        h.fail = false;
        vm.step_transition_mask(&mut h).unwrap();
        assert_eq!(vm.control().pc(), 10);
        assert_eq!(h.loaded, b"mask.png");
    }
    #[test]
    fn mask_host_is_not_called_during_window_wait() {
        let p = NativeProgram::decode(b"\x16\0\0\x66mask.png\0", 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        vm.step(|_| None).unwrap();
        let mut h = Host {
            fail: true,
            loaded: vec![],
        };
        assert!(matches!(
            vm.step_transition_mask(&mut h).unwrap(),
            ScriptStepOutcome::WaitingForMessageWindow(_)
        ));
        assert!(h.loaded.is_empty());
    }
}

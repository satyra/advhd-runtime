use crate::{NativeProgram, NativeScriptVm, SessionError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PnaCallbackDispatch {
    Idle,
    Called { from: usize, return_pc: usize },
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Current immutable instruction, including callback and nested call bodies.
    pub fn active_instruction(
        &self,
    ) -> Result<Option<advhd_script::Instruction<'bytes>>, SessionError> {
        let index = self
            .control
            .program
            .index(self.control.pc)
            .map_err(SessionError::Control)?;
        Ok(self.control.program.instructions.get(index).copied())
    }

    pub fn callback_batch_active(&self) -> bool {
        self.callback_batch
    }

    pub fn callback_active_context(&self) -> bool {
        self.callback_batch || !self.callback_frames.is_empty()
    }

    pub fn has_nested_text_waits(&self) -> bool {
        !self.callback_text_waits.is_empty()
    }

    /// Shared dispatch guard, also available to hosts for preflight diagnostics.
    /// Callback batches admit verified control, text, timers, PNA mode-1 waits
    /// and layer animation waits; parameter subsets are checked by each handler.
    /// Other instruction families remain explicit diagnostics before effects.
    pub fn validate_callback_instruction(&self) -> Result<(), SessionError> {
        if !self.callback_batch {
            return Ok(());
        }
        let Some(instruction) = self.active_instruction()? else {
            return Ok(());
        };
        // The verified callback-created E6 root must reach a timer/text wait
        // before yielding ownership. Returning to another body in that first
        // dispatch has not been established by the lifecycle oracle.
        if instruction.opcode == 0x05
            && self.parallel.is_some()
            && !self.parallel_child_dispatch_active()
        {
            return Err(SessionError::UnsupportedCallbackContext { pc: instruction.pc });
        }
        if instruction.opcode == 0x16 && !matches!(instruction.operands, [0, 0] | [0, 1]) {
            return Err(SessionError::UnsupportedCallbackInstruction {
                pc: instruction.pc,
                opcode: instruction.opcode,
            });
        }
        // Native 464290 operand 0 finishes the current cycle through the
        // existing clock/event path. Immediate stop leaves old waits registered;
        // that callback combination is not supported by this runtime.
        if instruction.opcode == 0x68 && instruction.operands != [0] {
            return Err(SessionError::UnsupportedCallbackInstruction {
                pc: instruction.pc,
                opcode: instruction.opcode,
            });
        }
        if matches!(
            instruction.opcode,
            0x01 | 0x02
                | 0x04
                | 0x05
                | 0x06
                | 0x09
                | 0x0b
                | 0x0e
                | 0x11
                | 0x12
                | 0x14
                | 0x17
                | 0x16
                | 0x45
                | 0x46
                | 0x47
                | 0x48
                | 0x52
                | 0x64
                | 0x65
                | 0x67
                | 0x68
                | 0x6e
                | 0x71
                | 0xe6
        ) {
            Ok(())
        } else {
            Err(SessionError::UnsupportedCallbackInstruction {
                pc: instruction.pc,
                opcode: instruction.opcode,
            })
        }
    }

    pub(crate) fn cancel_layer_registrations(&mut self, selector: &[u16]) {
        self.pna_session.cancel_layer_registrations(selector);
        self.animations.cancel_layer_registrations(selector);
    }

    /// Native AUTOREMOVE uses 4984A0 then 520F50, without opcode 37's extra
    /// associated-object pass. It then calls 5205A0, which rescans the remaining
    /// chain and can remove another layer's first ready callback. Preserve that
    /// observed behavior rather than deleting a saved registration identity.
    pub fn dispatch_ready_pna_autoremove<L, E>(
        &mut self,
        scene: &mut crate::SceneState<L, E>,
    ) -> Result<bool, SessionError> {
        let Some((target, layer, _)) = self.pending_pna_callback() else {
            return Ok(false);
        };
        if target != "AUTOREMOVE".encode_utf16().collect::<Vec<_>>() {
            return Ok(false);
        }
        let pc = self.control.pc;
        if self.callback_batch || self.parallel.is_some() {
            return Err(SessionError::UnsupportedCallbackContext { pc });
        }
        let selector = layer.to_vec();
        scene.clear_primary_layers_and_events(&selector, pc)?;
        self.cancel_layer_registrations(&selector);
        // Type-2 timer registrations and emitted completion events are not
        // layer registrations and survive the original 520F50 predicate.
        self.pna_session.remove_ready_callback();
        Ok(true)
    }

    /// Native 471900 selects ready registrations before querying ordinary waits.
    /// Successful call uses the same stack as opcode 04 and resumes the exact
    /// current PC, without restoring text objects on return. Existing timer
    /// and PNA registrations keep running but do not block this first dispatch batch.
    pub fn dispatch_ready_pna_callback(
        &mut self,
        mut resolve: impl FnMut(&[u16]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<PnaCallbackDispatch, SessionError> {
        let Some((target, _, _)) = self.pending_pna_callback() else {
            return Ok(PnaCallbackDispatch::Idle);
        };
        let pc = self.control.pc;
        if self.callback_batch
            || (self.parallel.is_some() && !self.parallel_child_dispatch_active())
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || (!self.pna_session.input_enabled && self.pna_session.has_input_wait())
            || (!self.timers.input_enabled && self.timers.has_input_wait())
        {
            return Err(SessionError::UnsupportedCallbackContext { pc });
        }
        if target == "AUTOREMOVE".encode_utf16().collect::<Vec<_>>() {
            return Err(SessionError::UnsupportedCallbackAutoRemove { pc });
        }
        if self.frames.len() == self.max_depth {
            return Err(SessionError::DepthLimit {
                pc,
                limit: self.max_depth,
            });
        }
        let program = resolve(target).ok_or(SessionError::MissingTarget { pc })?;
        program.index(0).map_err(SessionError::Control)?;
        self.frames.push((self.control.program, pc));
        self.callback_frames.push(self.frames.len());
        self.control.program = program;
        self.control.pc = 0;
        if let Some(wait) = self.pending_text.take() {
            self.callback_text_waits.push_back(wait);
        }
        self.callback_batch = true;
        self.pna_session.remove_ready_callback();
        Ok(PnaCallbackDispatch::Called {
            from: pc,
            return_pc: pc,
        })
    }

    /// End an observed native dispatch batch. Return alone is not a boundary:
    /// caller instructions continue until a new yield or the host ends the batch.
    /// Old text, timer and PNA registrations remain alive; the original text page
    /// is never restored. All waits block again at the next batch boundary.
    pub fn finish_callback_batch(&mut self) {
        if self.callback_batch {
            self.callback_batch = false;
            if self.pending_text.is_none() {
                self.pending_text = self.callback_text_waits.pop_back();
            }
        }
    }
}

#[cfg(test)]
mod cross_wait_tests {
    use super::*;
    use crate::{
        NativeControlVm, ScriptStepOutcome, TransitionCompletionHost, TransitionHost,
        TransitionSettings,
    };
    #[derive(Default)]
    struct Host {
        selected: usize,
    }
    impl TransitionCompletionHost for Host {
        fn clear_transition_capture(&mut self) {}
        fn has_mos(&mut self) -> bool {
            false
        }
        fn notify_mos(&mut self, _: bool) {}
        fn reset_special_layers(&mut self) {}
    }
    impl TransitionHost for Host {
        type Error = ();
        fn prepare_transition_resources(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn capture_present(&self) -> bool {
            true
        }
        fn effect_available(&self, _: u16) -> bool {
            true
        }
        fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
            self.selected += 1;
            Ok(())
        }
        fn clear_captured_layer(&mut self) {}
    }
    fn transition() -> Vec<u8> {
        let mut b = vec![0x65, 5, 0, 0];
        b.extend(0.1f32.to_le_bytes());
        b.extend(0.0f32.to_le_bytes());
        b.extend([2, 0]);
        b
    }
    fn shake() -> Vec<u8> {
        let mut b = vec![0x67, 3, 2, 0, 0];
        for f in [0.1f32, 20.0, 20.0, 0.0, 0.0] {
            b.extend(f.to_le_bytes());
        }
        b.push(2);
        b
    }
    const SETTINGS: TransitionSettings = TransitionSettings {
        speed: 0,
        first_tick_cap: 16,
    };
    #[test]
    fn callback_old_effects_bypass_first_batch_then_reblock() {
        for b in [transition(), shake()] {
            let p = NativeProgram::decode(&b, 2).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
            let mut host = Host::default();
            if b[0] == 0x65 {
                vm.step_transition(&mut host, SETTINGS).unwrap();
            } else {
                vm.step_scene_shake(SETTINGS).unwrap();
            }
            vm.callback_batch = true;
            assert!(!vm.transition_wait_blocks_dispatch());
            assert!(!vm.shake_wait_blocks_dispatch());
            vm.finish_callback_batch();
            assert!(matches!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition | ScriptStepOutcome::WaitingForSceneShake
            ));
            if b[0] == 0x65 {
                vm.advance_transition(1000);
                vm.advance_transition(1000);
                assert!(vm.consume_transition_completion(&mut host, true));
            } else {
                vm.advance_scene_shake(1000);
                vm.advance_scene_shake(1000);
                assert!(vm.consume_scene_shake_completion());
            }
            assert!(!vm.transition_wait_blocks_dispatch());
            assert!(!vm.shake_wait_blocks_dispatch());
        }
    }
    #[test]
    fn new_callback_effects_yield_and_restore_older_text_without_input() {
        for b in [transition(), shake()] {
            let p = NativeProgram::decode(&b, 2).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
            let wait = crate::TextWait {
                id: 7,
                from: 9,
                next_pc: 11,
            };
            vm.callback_batch = true;
            vm.callback_text_waits.push_back(wait);
            if b[0] == 0x65 {
                vm.step_transition(&mut Host::default(), SETTINGS).unwrap();
            } else {
                vm.step_scene_shake(SETTINGS).unwrap();
            }
            assert!(!vm.callback_batch_active());
            assert_eq!(vm.pending_text, Some(wait));
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForText(wait)
            );
        }
    }
    #[test]
    fn callback_same_effect_replacement_rejected_before_host_mutation() {
        for b in [transition(), shake()] {
            let mut body = b.clone();
            body.extend(&b);
            let p = NativeProgram::decode(&body, 2).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
            let mut host = Host::default();
            if b[0] == 0x65 {
                vm.step_transition(&mut host, SETTINGS).unwrap();
            } else {
                vm.step_scene_shake(SETTINGS).unwrap();
            }
            vm.callback_batch = true;
            if b[0] == 0x65 {
                assert!(matches!(
                    vm.step_transition(&mut host, SETTINGS),
                    Err(crate::TransitionError::Session(
                        SessionError::UnsupportedCallbackContext { .. }
                    ))
                ));
                assert_eq!(host.selected, 1);
            } else {
                assert!(matches!(
                    vm.step_scene_shake(SETTINGS),
                    Err(crate::ShakeError::Session(
                        SessionError::UnsupportedCallbackContext { .. }
                    ))
                ));
                assert_eq!(vm.scene_shake().unwrap().elapsed(), 0);
            }
            assert_eq!(vm.location().pc, b.len());
            assert!(vm.callback_batch_active());
        }
    }
    #[test]
    fn capture_and_window_real_completion_seal_callback_batch() {
        for b in [vec![0x64, 0], vec![0x16, 0, 0], vec![0x16, 0, 1]] {
            let p = NativeProgram::decode(&b, 1).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
            vm.callback_batch = true;
            match vm.step(|_| None).unwrap() {
                ScriptStepOutcome::SceneCaptureRequested(r) => {
                    assert!(vm.callback_batch_active());
                    vm.scene_captured(r.id).unwrap();
                }
                ScriptStepOutcome::MessageWindowRequested(r) => {
                    vm.message_window_applied(r.id, false).unwrap();
                }
                x => panic!("unexpected {x:?}"),
            }
            assert_eq!(vm.callback_batch_active(), b == [0x16, 0, 1]);
        }
    }
    #[test]
    fn callback_unknown_window_combinations_preserve_pc() {
        for bytes in [[0x16, 1, 0], [0x16, 255, 1]] {
            let p = NativeProgram::decode(&bytes, 1).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
            vm.callback_batch = true;
            assert!(matches!(
                vm.step(|_| None),
                Err(SessionError::UnsupportedCallbackInstruction {
                    pc: 0,
                    opcode: 0x16
                })
            ));
            assert_eq!(vm.location().pc, 0);
            assert!(vm.pending_message_window().is_none());
        }
    }

    #[test]
    fn callback_stop_shake_finishes_current_cycle_without_sealing_batch() {
        // round108-callback-stop-shake-oracle.json: 464290 clears repeat,
        // 515AF0 emits one natural type14, and 520600 preserves old text.
        for old_text in [false, true] {
            let mut bytes = shake();
            bytes[3..5].copy_from_slice(&2i16.to_le_bytes());
            bytes.extend([0x68, 0, 0x05]);
            let program = NativeProgram::decode(&bytes, 3).unwrap();
            let caller = NativeProgram::decode(&[0x05], 1).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
            vm.step_scene_shake(SETTINGS).unwrap();
            assert!(!vm.advance_scene_shake(16));
            assert!(!vm.advance_scene_shake(24));
            let wait = crate::TextWait {
                id: 7,
                from: 9,
                next_pc: 11,
            };
            if old_text {
                vm.callback_text_waits.push_back(wait);
            }
            vm.frames.push((&caller, 0));
            vm.callback_frames.push(1);
            vm.callback_batch = true;

            vm.step_scene_shake(SETTINGS).unwrap();
            assert!(vm.callback_batch_active());
            assert_eq!(vm.scene_shake().unwrap().elapsed(), 40);
            assert!(vm.scene_shake().unwrap().active());
            assert!(vm.has_pending_shake_wait());
            assert!(!vm.consume_scene_shake_completion());
            assert_eq!(vm.pending_text(), None);
            // Return remains in the first dispatch batch despite the old wait.
            assert!(matches!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::Returned { to: 0, .. }
            ));
            assert!(vm.callback_batch_active());
            assert_eq!(vm.depth(), 0);
            vm.finish_callback_batch();
            assert!(vm.shake_wait_blocks_dispatch());
            assert_eq!(vm.pending_text(), old_text.then_some(wait));

            assert!(!vm.advance_scene_shake(59));
            assert!(!vm.consume_scene_shake_completion());
            assert!(vm.advance_scene_shake(1));
            assert!(vm.consume_scene_shake_completion());
            assert!(!vm.advance_scene_shake(100));
            assert!(!vm.consume_scene_shake_completion());
            assert!(!vm.has_pending_shake_wait());
            if old_text {
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForText(wait)
                );
            }
        }
    }

    #[test]
    fn callback_stop_shake_without_active_effect_keeps_dispatch_batch() {
        let program = NativeProgram::decode(&[0x68, 0], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        vm.callback_batch = true;
        vm.step_scene_shake(SETTINGS).unwrap();
        assert_eq!(vm.location().pc, 2);
        assert!(vm.callback_batch_active());
        assert!(vm.scene_shake().is_none());
        assert!(!vm.has_pending_shake_wait());
    }

    #[test]
    fn callback_immediate_stop_shake_is_rejected_before_mutation() {
        for operand in [1, 255] {
            let mut bytes = shake();
            let stop_pc = bytes.len();
            bytes.extend([0x68, operand]);
            let program = NativeProgram::decode(&bytes, 2).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
            vm.step_scene_shake(SETTINGS).unwrap();
            vm.advance_scene_shake(16);
            vm.callback_batch = true;
            assert!(matches!(
                vm.step_scene_shake(SETTINGS),
                Err(crate::ShakeError::Session(SessionError::UnsupportedCallbackInstruction { pc, opcode: 0x68 })) if pc == stop_pc
            ));
            assert_eq!(vm.location().pc, stop_pc);
            assert!(vm.callback_batch_active());
            assert!(vm.scene_shake().unwrap().active());
            assert_eq!(vm.scene_shake().unwrap().elapsed(), 16);
            assert!(vm.has_pending_shake_wait());
        }
    }
}

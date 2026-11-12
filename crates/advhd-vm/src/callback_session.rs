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
        // Type-0 can select an earlier type-5 record before the new text page.
        // Its selected-record cleanup remains an explicit unsupported boundary.
        if instruction.opcode == 0x14 && self.has_animation_registrations() {
            return Err(SessionError::UnsupportedCallbackContext { pc: instruction.pc });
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
                | 0x45
                | 0x46
                | 0x47
                | 0x48
                | 0x52
                | 0x6e
                | 0x71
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
            || self.parallel.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.pna_session.has_input_wait()
            || self.has_pending_shake_wait()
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

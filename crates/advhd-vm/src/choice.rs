use advhd_script::native_choice::{parse_choices, ChoiceEntry};

use crate::{NativeProgram, NativeScriptVm, ScriptStepOutcome, SessionError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceError {
    UnsupportedContext { pc: usize },
    UnsupportedAvailability { pc: usize, id: u16, mode: i8 },
    UnsupportedAction { pc: usize, id: u16, opcode: u8 },
    Unavailable { pc: usize, id: u16 },
    Session(SessionError),
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Visible options for the verified flag-gated root script selection.
    pub fn choice_options(&self) -> Result<Vec<ChoiceEntry<'bytes>>, ChoiceError> {
        let location = self.location();
        let pc = location.pc;
        let Some(0x0f) = location.opcode else {
            return Err(ChoiceError::UnsupportedContext { pc });
        };
        if !self.frames.is_empty() || self.parallel.is_some() || self.parallel_wait_pending() {
            return Err(ChoiceError::UnsupportedContext { pc });
        }
        let program = self.control.program;
        let i = program
            .index(pc)
            .map_err(SessionError::Control)
            .map_err(ChoiceError::Session)?;
        let mut options = Vec::new();
        for entry in parse_choices(program.instructions[i].operands)
            .expect("profile decoder validated choice entries")
        {
            if entry.availability_mode != 0 {
                return Err(ChoiceError::UnsupportedAvailability {
                    pc,
                    id: entry.id,
                    mode: entry.availability_mode,
                });
            }
            let index = self
                .control
                .flag_index(&entry.availability_value.to_le_bytes())
                .map_err(SessionError::Control)
                .map_err(ChoiceError::Session)?;
            if self.control.flags[index] {
                options.push(entry);
            }
        }
        Ok(options)
    }

    pub fn choose_script(
        &mut self,
        id: u16,
        resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, ChoiceError> {
        self.validate_callback_instruction()
            .map_err(ChoiceError::Session)?;
        let location = self.location();
        let pc = location.pc;
        let option = self
            .choice_options()?
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or(ChoiceError::Unavailable { pc, id })?;
        if option.action_opcode != 0x07 {
            return Err(ChoiceError::UnsupportedAction {
                pc,
                id,
                opcode: option.action_opcode,
            });
        }
        let origin = location.origin;
        let name = &option.action_operands[..option.action_operands.len() - 1];
        let outcome = self
            .transfer_script(name, resolve)
            .map_err(ChoiceError::Session)?;
        if let Some(origin) = origin {
            self.read_choices
                .entry(origin.to_owned())
                .or_default()
                .insert(id);
        }
        Ok(outcome)
    }

    pub fn choice_was_read(&self, script: &str, id: u16) -> bool {
        self.read_choices
            .get(script)
            .is_some_and(|ids| ids.contains(&id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NativeControlVm;

    #[test]
    fn original_choice_confirm_filters_flags_and_records_read_id_on_transfer() {
        let program = NativeProgram::decode(
            b"\x0f\x02\x01\0a\0\0\x0b\0\x07first\0\x02\0b\0\0\x0c\0\x07second\0",
            1,
        )
        .unwrap()
        .with_origin("SELECT".into());
        let target = NativeProgram::decode(b"\xff", 1)
            .unwrap()
            .with_origin("FIRST".into());
        let mut flags = vec![false; 13];
        flags[11] = true;
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, flags, 0).unwrap(), 0);
        assert_eq!(vm.choice_options().unwrap()[0].id, 1);
        assert_eq!(
            vm.choose_script(2, |_| Some(&target)),
            Err(ChoiceError::Unavailable { pc: 0, id: 2 })
        );
        assert_eq!(
            vm.choose_script(1, |_| None),
            Err(ChoiceError::Session(SessionError::MissingTarget { pc: 0 }))
        );
        assert!(!vm.choice_was_read("SELECT", 1));
        vm.choose_script(1, |name| {
            assert_eq!(name, b"first");
            Some(&target)
        })
        .unwrap();
        assert_eq!(vm.location().origin, Some("FIRST"));
        assert!(vm.choice_was_read("SELECT", 1));
    }
}

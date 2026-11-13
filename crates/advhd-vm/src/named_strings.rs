use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringMode {
    Expanded,
    Literal,
    Resource,
}
#[derive(Debug, Clone, Copy)]
pub struct StringLimits {
    pub max_expansions: usize,
    pub max_units: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedStringError {
    InvalidKey,
    ExpansionLimit,
    LengthLimit,
    UnsupportedCaseMapping,
}

#[derive(Default, Clone)]
pub struct NamedStrings {
    values: BTreeMap<Vec<u16>, Vec<u16>>,
    dirty: bool,
}
impl NamedStrings {
    /// Assign an already decoded/resolved value. Empty values do not erase keys.
    pub fn assign(&mut self, key: Vec<u16>, value: Vec<u16>) -> Result<(), NamedStringError> {
        if key.first() != Some(&u16::from(b'@')) {
            return Err(NamedStringError::InvalidKey);
        }
        self.values.insert(key, value);
        self.dirty = true;
        Ok(())
    }
    pub fn get(&self, key: &[u16]) -> Option<&[u16]> {
        self.values.get(key).map(Vec::as_slice)
    }
    pub fn len(&self) -> usize {
        self.values.len()
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
    pub fn dirty(&self) -> bool {
        self.dirty
    }
    pub(crate) fn clear(&mut self) {
        self.values.clear();
        self.dirty = true;
    }
    pub fn resolve(
        &self,
        value: &[u16],
        mode: StringMode,
        limits: StringLimits,
    ) -> Result<Vec<u16>, NamedStringError> {
        let source = if mode != StringMode::Literal {
            self.get(value)
        } else {
            None
        };
        let source_value = source.unwrap_or(value);
        if source_value.len() > limits.max_units {
            return Err(NamedStringError::LengthLimit);
        }
        let mut out = source_value.to_vec();
        if mode == StringMode::Literal {
            return Ok(out);
        }
        if mode == StringMode::Resource && source.is_some() {
            for unit in &mut out {
                if *unit > 127 {
                    return Err(NamedStringError::UnsupportedCaseMapping);
                }
                *unit = (*unit as u8).to_ascii_uppercase() as u16;
            }
        }
        let mut expansions = 0;
        while let (Some(start), Some(end)) = (
            out.iter().position(|&c| c == u16::from(b'<')),
            out.iter().position(|&c| c == u16::from(b'>')),
        ) {
            if end < start {
                break;
            }
            if expansions == limits.max_expansions {
                return Err(NamedStringError::ExpansionLimit);
            }
            expansions += 1;
            let replacement = self.get(&out[start + 1..end]).unwrap_or(&[]);
            let length = out.len() - (end - start + 1);
            if replacement.len() > limits.max_units - length {
                return Err(NamedStringError::LengthLimit);
            }
            out.splice(start..=end, replacement.iter().copied());
        }
        Ok(out)
    }
}

#[derive(Debug)]
pub enum NamedStringStepError<E> {
    Session(SessionError),
    Decode(E),
    NotAssignment { pc: usize },
    State { pc: usize, error: NamedStringError },
}
impl NativeScriptVm<'_, '_> {
    pub fn named_strings(&self) -> &NamedStrings {
        &self.named_strings
    }
    pub fn step_named_string<E>(
        &mut self,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, NamedStringStepError<E>> {
        self.validate_callback_instruction()
            .map_err(NamedStringStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(NamedStringStepError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x6e) {
            return Err(NamedStringStepError::NotAssignment { pc: from });
        }
        let i = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| NamedStringStepError::Session(SessionError::Control(e)))?];
        let end = i.operands.iter().position(|&b| b == 0).unwrap();
        let key = decode(&i.operands[..end]).map_err(NamedStringStepError::Decode)?;
        let raw = decode(&i.operands[end + 1..i.operands.len() - 1])
            .map_err(NamedStringStepError::Decode)?;
        let state_error = |error| NamedStringStepError::State { pc: from, error };
        if key.len() > limits.max_units {
            return Err(state_error(NamedStringError::LengthLimit));
        }
        let value = self
            .named_strings
            .resolve(&raw, StringMode::Expanded, limits)
            .map_err(state_error)?;
        self.named_strings.assign(key, value).map_err(state_error)?;
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: i.next_pc,
            opcode: 0x6e,
        }))
    }
}

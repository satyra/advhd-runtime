use crate::{NativeControlVm, NativeProgram, StepOutcome, VmError};

/// Immutable-program call subset. The host owns name resolution and script versions.
pub struct NativeScriptVm<'program, 'bytes> {
    pub(crate) control: NativeControlVm<'program, 'bytes>,
    pub(crate) frames: Vec<(&'program NativeProgram<'bytes>, usize)>,
    max_depth: usize,
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn new(control: NativeControlVm<'program, 'bytes>, max_depth: usize) -> Self {
        Self {
            control,
            frames: Vec::new(),
            max_depth,
        }
    }

    pub fn control(&self) -> &NativeControlVm<'program, 'bytes> {
        &self.control
    }
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    pub fn step(
        &mut self,
        mut resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, SessionError> {
        let pc = self.control.pc;
        let position = self
            .control
            .program
            .index(pc)
            .map_err(SessionError::Control)?;
        let Some(instruction) = self.control.program.instructions.get(position) else {
            return Ok(ScriptStepOutcome::Control(StepOutcome::AtEndOfBody));
        };
        match instruction.opcode {
            0x04 => {
                if self.frames.len() == self.max_depth {
                    return Err(SessionError::DepthLimit {
                        pc,
                        limit: self.max_depth,
                    });
                }
                // The profile decoder guarantees exactly one NUL-terminated operand.
                let name = &instruction.operands[..instruction.operands.len() - 1];
                let target = resolve(name).ok_or(SessionError::MissingTarget { pc })?;
                target.index(0).map_err(SessionError::Control)?;
                let return_pc = instruction.next_pc;
                self.frames.push((self.control.program, return_pc));
                self.control.program = target;
                self.control.pc = 0;
                Ok(ScriptStepOutcome::Called {
                    from: pc,
                    return_pc,
                })
            }
            0x05 => {
                let &(program, return_pc) =
                    self.frames.last().ok_or(SessionError::EmptyStack { pc })?;
                self.control.program = program;
                self.control.pc = return_pc;
                self.frames.pop();
                Ok(ScriptStepOutcome::Returned {
                    from: pc,
                    to: return_pc,
                })
            }
            _ => self
                .control
                .step()
                .map(ScriptStepOutcome::Control)
                .map_err(SessionError::Control),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptStepOutcome {
    Control(StepOutcome),
    Called { from: usize, return_pc: usize },
    Returned { from: usize, to: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionError {
    Control(VmError),
    MissingTarget { pc: usize },
    DepthLimit { pc: usize, limit: usize },
    EmptyStack { pc: usize },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Control(error) => error.fmt(f),
            Self::MissingTarget { pc } => write!(f, "VM at 0x{pc:X}: unresolved call target"),
            Self::DepthLimit { pc, limit } => write!(f, "VM at 0x{pc:X}: call depth limit {limit}"),
            Self::EmptyStack { pc } => write!(f, "VM at 0x{pc:X}: return with empty stack"),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Control(error) => Some(error),
            _ => None,
        }
    }
}

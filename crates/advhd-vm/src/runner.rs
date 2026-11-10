use crate::{NativeProgram, NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionLocation<'a> {
    pub origin: Option<&'a str>,
    pub pc: usize,
    pub opcode: Option<u8>,
    pub depth: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnFrame<'a> {
    pub origin: Option<&'a str>,
    pub return_pc: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepTrace<'a> {
    pub before: ExecutionLocation<'a>,
    pub after: ExecutionLocation<'a>,
    pub result: Result<ScriptStepOutcome, SessionError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStop {
    WaitingForSceneCapture(crate::SceneCaptureRequest),
    WaitingForMessageWindow(crate::MessageWindowRequest),
    BudgetExhausted,
    AtEndOfBody,
    Blocked(SessionError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOutcome {
    /// Successfully executed instructions; failed attempts and EOF are excluded.
    pub steps: usize,
    pub stop: RunStop,
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn location(&self) -> ExecutionLocation<'program> {
        let program = self.control.program;
        let index = program
            .index(self.control.pc)
            .expect("VM PC remains a validated boundary");
        ExecutionLocation {
            origin: program.origin.as_deref(),
            pc: self.control.pc,
            opcode: program.instructions.get(index).map(|i| i.opcode),
            depth: self.depth(),
        }
    }

    pub fn call_stack(&self) -> impl Iterator<Item = ReturnFrame<'program>> + '_ {
        self.frames.iter().map(|&(program, return_pc)| ReturnFrame {
            origin: program.origin.as_deref(),
            return_pc,
        })
    }

    pub fn run(
        &mut self,
        max_steps: usize,
        mut resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
        mut trace: impl FnMut(StepTrace<'program>),
    ) -> RunOutcome {
        for steps in 0..max_steps {
            let before = self.location();
            let result = self.step(&mut resolve);
            trace(StepTrace {
                before,
                after: self.location(),
                result,
            });
            match result {
                Ok(
                    ScriptStepOutcome::SceneCaptureRequested(request)
                    | ScriptStepOutcome::WaitingForSceneCapture(request),
                ) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForSceneCapture(request),
                    };
                }
                Ok(
                    ScriptStepOutcome::MessageWindowRequested(request)
                    | ScriptStepOutcome::WaitingForMessageWindow(request),
                ) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForMessageWindow(request),
                    }
                }
                Err(error) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::Blocked(error),
                    }
                }
                Ok(ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::AtEndOfBody,
                    }
                }
                Ok(_) => {}
            }
        }
        RunOutcome {
            steps: max_steps,
            stop: RunStop::BudgetExhausted,
        }
    }
}

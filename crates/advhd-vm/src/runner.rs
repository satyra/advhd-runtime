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
    WaitingForText(crate::TextWait),
    WaitingForAnimation,
    WaitingForPnaAnimation,
    WaitingForSceneShake,
    WaitingForTimer,
    WaitingForTransition,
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
        trace: impl FnMut(StepTrace<'program>),
    ) -> RunOutcome {
        self.run_using(max_steps, |vm| vm.step(&mut resolve), trace)
    }

    /// Run against the host's explicit scene; retains the same budget and trace
    /// semantics as `run`. No implicit scene or renderer completion is supplied.
    pub fn run_with_scene<L, E>(
        &mut self,
        scene: &mut crate::SceneState<L, E>,
        max_steps: usize,
        mut resolve: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
        trace: impl FnMut(StepTrace<'program>),
    ) -> RunOutcome {
        self.run_using(
            max_steps,
            |vm| vm.step_with_scene(scene, &mut resolve),
            trace,
        )
    }

    fn run_using(
        &mut self,
        max_steps: usize,
        mut step: impl FnMut(&mut Self) -> Result<ScriptStepOutcome, SessionError>,
        mut trace: impl FnMut(StepTrace<'program>),
    ) -> RunOutcome {
        for steps in 0..max_steps {
            let before = self.location();
            let result = step(self);
            trace(StepTrace {
                before,
                after: self.location(),
                result,
            });
            match result {
                Ok(ScriptStepOutcome::TextDispatched(wait)) => {
                    return RunOutcome {
                        steps: steps + 1,
                        stop: RunStop::WaitingForText(wait),
                    };
                }
                Ok(ScriptStepOutcome::WaitingForText(wait)) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForText(wait),
                    };
                }
                Ok(ScriptStepOutcome::WaitingForPnaAnimation) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForPnaAnimation,
                    };
                }
                Ok(ScriptStepOutcome::WaitingForAnimation) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForAnimation,
                    };
                }
                Ok(ScriptStepOutcome::WaitingForSceneShake) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForSceneShake,
                    };
                }
                Ok(ScriptStepOutcome::WaitingForTimer) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForTimer,
                    };
                }
                Ok(ScriptStepOutcome::WaitingForTransition) => {
                    return RunOutcome {
                        steps,
                        stop: RunStop::WaitingForTransition,
                    };
                }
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

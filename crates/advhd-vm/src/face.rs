use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome};

pub trait FaceHost {
    type Error;
    /// Apply the configured faceRead callback. An empty resource removes the
    /// system face layer. A successful change must leave other layers intact.
    fn apply_face(&mut self, resource: Option<&str>) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum FaceError<E> {
    Session(SessionError),
    Unsupported { pc: usize },
    Host(E),
}

impl NativeScriptVm<'_, '_> {
    /// Verified bare ASCII resource stems and the empty remove operation.
    pub fn step_face<H: FaceHost>(
        &mut self,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, FaceError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(FaceError::Session)?;
        if self.parallel_wait_pending() {
            return self.step(|_| None).map_err(FaceError::Session);
        }
        let pc = self.control.pc;
        let program = self.control.program;
        let instruction = program
            .index(pc)
            .ok()
            .and_then(|index| program.instructions.get(index))
            .filter(|instruction| instruction.opcode == 0x32)
            .ok_or(FaceError::Unsupported { pc })?;
        let stem = &instruction.operands[..instruction.operands.len() - 1];
        if !stem
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            return Err(FaceError::Unsupported { pc });
        }
        let name = if stem.is_empty() {
            String::new()
        } else {
            format!(
                "{}.png",
                std::str::from_utf8(stem).expect("validated ASCII stem")
            )
        };
        if self.face_name != name {
            host.apply_face((!name.is_empty()).then_some(name.as_str()))
                .map_err(FaceError::Host)?;
            self.face_name = name;
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: 0x32,
        }))
    }
}

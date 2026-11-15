use crate::{NativeScriptVm, SessionError};

/// Candidate 1.9.9.10 opcode 64 mode 00, native capture stage 1.
/// This requires a renderer capture, not a timer or an input acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SceneCaptureRequest {
    pub id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneCaptureProgress {
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct PendingCapture {
    pub request: SceneCaptureRequest,
    pub(crate) next_pc: usize,
}

impl NativeScriptVm<'_, '_> {
    pub fn pending_scene_capture(&self) -> Option<SceneCaptureRequest> {
        self.pending_capture.map(|pending| pending.request)
    }

    pub(crate) fn begin_scene_capture(
        &mut self,
        mode: u8,
        next_pc: usize,
    ) -> Result<SceneCaptureRequest, SessionError> {
        if mode != 0 {
            return Err(SessionError::UnsupportedSceneCaptureMode {
                pc: self.control.pc,
                mode,
            });
        }
        let id = self.next_capture_id;
        self.next_capture_id = id
            .checked_add(1)
            .ok_or(SessionError::SceneCaptureIdsExhausted)?;
        let request = SceneCaptureRequest { id };
        self.pending_capture = Some(PendingCapture { request, next_pc });
        Ok(request)
    }

    /// Call only after the stage-1 image is retained for the later transition,
    /// layer preparation succeeded, and the originating dispatch batch ended.
    /// A failed or unavailable renderer must leave the request pending.
    pub fn scene_captured(&mut self, id: u64) -> Result<SceneCaptureProgress, SessionError> {
        let pending = self
            .pending_capture
            .ok_or(SessionError::NoSceneCaptureRequest)?;
        if pending.request.id != id {
            return Err(SessionError::SceneCaptureTokenMismatch {
                expected: pending.request.id,
                received: id,
            });
        }
        let progress = SceneCaptureProgress {
            from: self.control.pc,
            to: pending.next_pc,
        };
        self.control.pc = pending.next_pc;
        self.pending_capture = None;
        self.finish_callback_batch();
        Ok(progress)
    }
}

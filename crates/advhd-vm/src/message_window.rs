use crate::{NativeScriptVm, SessionError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MessageWindowOperation {
    Open,
    Close,
    Reset,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MessageWindowRequest {
    pub id: u64,
    pub raw: [u8; 2],
    pub operation: MessageWindowOperation,
    pub callback_argument: bool,
    pub end_dispatch_batch: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MessageWindowPhase {
    Application,
    Effect,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageWindowProgress {
    WaitingForEffect,
    Completed { from: usize, to: usize },
}
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct PendingWindow {
    pub request: MessageWindowRequest,
    pub phase: MessageWindowPhase,
    pub(crate) next_pc: usize,
}

impl NativeScriptVm<'_, '_> {
    pub fn pending_message_window(&self) -> Option<(MessageWindowRequest, MessageWindowPhase)> {
        self.pending_window.map(|p| (p.request, p.phase))
    }

    pub(crate) fn begin_message_window(
        &mut self,
        first: u8,
        second: u8,
        next_pc: usize,
    ) -> Result<MessageWindowRequest, SessionError> {
        let id = self.next_window_id;
        self.next_window_id = id
            .checked_add(1)
            .ok_or(SessionError::MessageWindowIdsExhausted)?;
        let reset = first == 255;
        let operation = if reset {
            MessageWindowOperation::Reset
        } else if first == 0 {
            MessageWindowOperation::Close
        } else {
            MessageWindowOperation::Open
        };
        let request = MessageWindowRequest {
            id,
            raw: [first, second],
            operation,
            callback_argument: !reset && second != 0,
            end_dispatch_batch: !reset && second == 0,
        };
        self.pending_window = Some(PendingWindow {
            request,
            phase: MessageWindowPhase::Application,
            next_pc,
        });
        Ok(request)
    }

    pub fn message_window_applied(
        &mut self,
        id: u64,
        effect_active: bool,
    ) -> Result<MessageWindowProgress, SessionError> {
        let pending = self.check_window_event(id, MessageWindowPhase::Application)?;
        if pending.request.end_dispatch_batch && effect_active {
            self.pending_window = Some(PendingWindow {
                phase: MessageWindowPhase::Effect,
                ..pending
            });
            Ok(MessageWindowProgress::WaitingForEffect)
        } else {
            Ok(self.finish_window(pending))
        }
    }

    pub fn message_window_effect_changed(
        &mut self,
        id: u64,
        active: bool,
    ) -> Result<MessageWindowProgress, SessionError> {
        let pending = self.check_window_event(id, MessageWindowPhase::Effect)?;
        if active {
            Ok(MessageWindowProgress::WaitingForEffect)
        } else {
            Ok(self.finish_window(pending))
        }
    }

    fn check_window_event(
        &self,
        id: u64,
        phase: MessageWindowPhase,
    ) -> Result<PendingWindow, SessionError> {
        let pending = self
            .pending_window
            .ok_or(SessionError::NoMessageWindowRequest)?;
        if pending.request.id != id {
            return Err(SessionError::MessageWindowTokenMismatch {
                expected: pending.request.id,
                received: id,
            });
        }
        if pending.phase != phase {
            return Err(SessionError::MessageWindowPhaseMismatch);
        }
        Ok(pending)
    }

    fn finish_window(&mut self, pending: PendingWindow) -> MessageWindowProgress {
        let from = self.control.pc;
        self.control.pc = pending.next_pc;
        self.pending_window = None;
        if pending.request.end_dispatch_batch {
            self.finish_callback_batch();
        }
        MessageWindowProgress::Completed {
            from,
            to: self.control.pc,
        }
    }
}

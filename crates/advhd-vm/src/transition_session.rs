use advhd_script::native_effects::{EffectDiagnosticError, TimingPlan, TransitionParameters};

use crate::{
    consume_transition_notification, NativeScriptVm, OneShotTransitionDriver, ScriptStepOutcome,
    SessionError, TransitionClock, TransitionCompletionHost, TransitionTick,
};

/// One script execution context, empty callback-string subset of opcode 65.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct TransitionSession {
    driver: OneShotTransitionDriver,
    pub(crate) waiting: bool,
    active: bool,
    // Existing two-bit snapshot layout: 10 additive flash, 01 short crop,
    // 11 the verified 700ms fade with two position inputs, 00 other.
    async_additive_flash: bool,
    async_short_crop: bool,
    completions_pending: usize,
}

/// Backend work which opcode 65 actually needs. No implicit success backend.
/// Preparation includes the resource-cache/prefetch boundary (4421E0/484E20);
/// it must preserve execution state. All methods operate on the same scene.
pub trait TransitionHost: TransitionCompletionHost {
    type Error;
    fn prepare_transition_resources(&mut self) -> Result<(), Self::Error>;
    fn capture_present(&self) -> bool;
    fn effect_available(&self, index: u16) -> bool;
    /// Initialize/select the effect before its clock becomes active.
    fn select_transition(&mut self, index: u16, style: u8) -> Result<(), Self::Error>;
    /// Zero-duration 65 clears captured-layer state, but does not invoke 515A90
    /// or cancel an already running controller clock.
    fn clear_captured_layer(&mut self);
}

#[derive(Debug, Clone, Copy)]
pub struct TransitionSettings {
    pub speed: i32,
    pub first_tick_cap: u32,
}

#[derive(Debug)]
pub enum TransitionError<E> {
    Session(SessionError),
    NotTransition { pc: usize },
    CallbackUnsupported { pc: usize },
    Timing(EffectDiagnosticError),
    Host(E),
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Explicit 65 dispatch. Other instruction families retain their own hosts.
    /// A successful dispatch with capture present ends the current native batch,
    /// even in asynchronous mode 0; the caller must yield at that boundary.
    pub fn step_transition<H: TransitionHost>(
        &mut self,
        host: &mut H,
        settings: TransitionSettings,
    ) -> Result<ScriptStepOutcome, TransitionError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(TransitionError::Session)?;
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        let from = self.control.pc;
        // A second native registration would survive the singleton controller
        // replacement. That overlapping same-name subset is not implemented.
        if self.callback_active_context() && self.transition.active {
            return Err(TransitionError::Session(
                SessionError::UnsupportedCallbackContext { pc: from },
            ));
        }
        if self.location().opcode != Some(0x65) {
            return Err(TransitionError::NotTransition { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| TransitionError::Session(SessionError::Control(e)))?];
        let parameters = TransitionParameters::parse(instruction.operands)
            .expect("profile decoder validated 65 operands");
        if !parameters.resource.is_empty() {
            return Err(TransitionError::CallbackUnsupported { pc: from });
        }
        // Validate supported numeric input before touching host state.
        let timing = parameters
            .timing_plan(settings.speed)
            .map_err(TransitionError::Timing)?;
        host.prepare_transition_resources()
            .map_err(TransitionError::Host)?;
        let capture = host.capture_present();
        let mut started = false;
        if capture {
            match timing {
                TimingPlan::Clear => host.clear_captured_layer(),
                TimingPlan::Start {
                    primary_ticks,
                    secondary_ticks,
                } => {
                    // 4990A0 rejects occupied clocks before checking the effect.
                    if self.transition.driver.clock().is_none()
                        && host.effect_available(parameters.effective_index())
                    {
                        host.select_transition(parameters.effective_index(), parameters.style)
                            .map_err(TransitionError::Host)?;
                        started = self.transition.driver.try_start(
                            TransitionClock::with_style(
                                primary_ticks,
                                secondary_ticks,
                                settings.first_tick_cap,
                                parameters.style,
                            ),
                            true,
                        );
                        if started {
                            let dual_position_fade = parameters.effective_index() == 0
                                && parameters.style == 0
                                && parameters.mode == 0
                                && parameters.primary == 0.7
                                && parameters.secondary == 0.0;
                            self.transition.async_additive_flash = dual_position_fade
                                || parameters.effective_index() == 22
                                    && parameters.style == 0
                                    && parameters.mode == 0
                                    && parameters.primary == 3.0
                                    && parameters.secondary == 0.0;
                            self.transition.async_short_crop = dual_position_fade
                                || parameters.effective_index() == 38
                                    && parameters.style == 0
                                    && parameters.mode == 0
                                    && parameters.primary == 0.3
                                    && parameters.secondary == 0.0;
                        }
                    }
                    // Original handler ignores the start result: a missing effect
                    // can leave a registered wait unresolved. Never auto-complete it.
                    self.transition.active = true;
                    self.transition.waiting = parameters.mode != 0;
                }
            }
        }
        self.control.pc = instruction.next_pc;
        if capture {
            self.finish_callback_batch();
        }
        Ok(ScriptStepOutcome::TransitionDispatched {
            from,
            to: instruction.next_pc,
            started,
            batch_end: capture,
        })
    }

    /// Controller ticks generate an event, not a script acknowledgement.
    pub fn advance_transition(&mut self, delta: u32) -> TransitionTick {
        let tick = self.transition.driver.advance(delta);
        self.transition.completions_pending += usize::from(tick.completion_event);
        tick
    }

    /// Consume only an event actually emitted by the owned controller. The
    /// single-context empty-callback subset has at most one blocking registration.
    /// Returns false without host side effects when no completion was produced.
    pub fn consume_transition_completion(
        &mut self,
        host: &mut impl TransitionCompletionHost,
        notifications: bool,
    ) -> bool {
        if self.transition.completions_pending == 0 {
            return false;
        }
        self.transition.completions_pending -= 1;
        // 520600 removes the matching empty-callback registration and returns
        // -1. The outer dispatcher therefore takes 472F0D, even for a wait.
        self.transition.waiting = false;
        consume_transition_notification(host, notifications, &mut self.transition.active);
        true
    }

    pub(crate) fn cancel_parallel_transition(&mut self, host: &mut impl TransitionHost) {
        self.transition = TransitionSession::default();
        host.clear_transition_capture();
    }

    pub fn transition_wait_blocks_dispatch(&self) -> bool {
        !self.callback_batch && self.transition.waiting
    }

    pub fn transition_active(&self) -> bool {
        self.transition.active
    }

    pub(crate) fn async_additive_flash_running(&self) -> bool {
        self.transition.async_additive_flash
            && !self.transition.async_short_crop
            && self.transition.driver.clock().is_some()
    }

    pub(crate) fn async_short_crop_running(&self) -> bool {
        self.transition.async_short_crop
            && !self.transition.async_additive_flash
            && self.transition.driver.clock().is_some()
    }

    pub(crate) fn async_dual_position_fade_running(&self) -> bool {
        self.transition.async_additive_flash
            && self.transition.async_short_crop
            && self.transition.driver.clock().is_some()
    }

    pub fn transition_progress(&self) -> Option<f32> {
        self.transition
            .driver
            .clock()
            .map(TransitionClock::progress)
    }
}

#[cfg(test)]
mod marker_snapshot_tests {
    use super::*;

    #[test]
    fn legacy_marker_layout_and_new_pair_roundtrip_without_new_fields() {
        let program = crate::NativeProgram::decode(&[], 1).unwrap();
        for (additive, crop) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut driver = OneShotTransitionDriver::default();
            assert!(driver.try_start(TransitionClock::new(700, 0, 16), true));
            let legacy_fields = (driver, false, true, additive, crop, 0usize);
            let bytes = bincode::serialize(&legacy_fields).unwrap();
            let session: TransitionSession = bincode::deserialize(&bytes).unwrap();
            assert_eq!(bincode::serialize(&session).unwrap(), bytes);
            let mut vm =
                NativeScriptVm::new(crate::NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.transition = session;
            assert_eq!(vm.async_additive_flash_running(), additive && !crop);
            assert_eq!(vm.async_short_crop_running(), crop && !additive);
            assert_eq!(vm.async_dual_position_fade_running(), additive && crop);
        }
    }
}

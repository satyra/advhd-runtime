use crate::{TransitionClock, TransitionClockPhase};

/// Observed one-shot controller update (515AF0), not renderer completion or
/// consumption of the resulting native event 6.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransitionTick {
    pub clock_finished: bool,
    pub completion_event: bool,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct OneShotTransitionDriver {
    clock: Option<TransitionClock>,
    emit_completion: bool,
}

impl OneShotTransitionDriver {
    /// Mirrors the occupied-clock rejection in 4990A0. Effect availability and
    /// resource preparation must be checked by the caller before starting.
    pub fn try_start(&mut self, clock: TransitionClock, emit_completion: bool) -> bool {
        if self.clock.is_some() {
            return false;
        }
        self.clock = Some(clock);
        self.emit_completion = emit_completion;
        true
    }

    pub fn clock(&self) -> Option<&TransitionClock> {
        self.clock.as_ref()
    }

    /// Emit at most one event, then release the finished clock, as in 515B47..
    /// 515B8A. The runtime must separately consume that event and perform the
    /// scene cleanup/host notification before releasing a script wait.
    pub fn advance(&mut self, delta: u32) -> TransitionTick {
        let Some(clock) = self.clock.as_mut() else {
            return TransitionTick::default();
        };
        if clock.advance(delta) != TransitionClockPhase::Finished {
            return TransitionTick::default();
        }
        self.clock = None;
        TransitionTick {
            clock_finished: true,
            completion_event: self.emit_completion,
        }
    }
}

/// Observed one-shot 0x65 clock only. Completion is not a renderer/queue acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionClockPhase {
    Delay,
    Active,
    Finished,
}

/// Platform-neutral translation of the one-shot 427F10/427F70/428830 path.
/// The host supplies tick deltas and the resolved first-frame cap; no wall clock
/// unit or original global frame-rate configuration is inferred here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionClock {
    duration: u32,
    delay: u32,
    first_tick_cap: u32,
    first_tick: bool,
    elapsed: u32,
    delay_elapsed: u32,
    phase: TransitionClockPhase,
}

impl TransitionClock {
    pub fn new(duration: u32, delay: u32, first_tick_cap: u32) -> Self {
        Self {
            duration: duration.max(1),
            delay,
            first_tick_cap,
            first_tick: true,
            elapsed: 0,
            delay_elapsed: 0,
            phase: if delay == 0 {
                TransitionClockPhase::Active
            } else {
                TransitionClockPhase::Delay
            },
        }
    }

    pub fn phase(&self) -> TransitionClockPhase {
        self.phase
    }
    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }
    pub fn delay_elapsed(&self) -> u32 {
        self.delay_elapsed
    }
    pub(crate) fn progress(&self) -> f32 {
        (f64::from(self.elapsed) / f64::from(self.duration)) as f32
    }

    pub fn advance(&mut self, mut delta: u32) -> TransitionClockPhase {
        if self.phase == TransitionClockPhase::Finished {
            return self.phase;
        }
        if self.first_tick {
            delta = delta.min(self.first_tick_cap);
            self.first_tick = false;
        }
        if self.phase == TransitionClockPhase::Delay {
            self.delay_elapsed = self.delay_elapsed.wrapping_add(delta);
            if self.delay_elapsed < self.delay {
                return self.phase;
            }
            delta = self.delay_elapsed - self.delay;
            self.phase = TransitionClockPhase::Active;
        }
        if delta != 0 {
            self.elapsed = self.elapsed.wrapping_add(delta).min(self.duration);
            if self.elapsed == self.duration {
                self.phase = TransitionClockPhase::Finished;
            }
        }
        self.phase
    }
}

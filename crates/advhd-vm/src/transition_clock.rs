/// Observed one-shot 0x65 clock only. Completion is not a renderer/queue acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransitionClockPhase {
    Delay,
    Active,
    Finished,
}

/// Platform-neutral translation of the one-shot 427F10/427F70/428830 path.
/// The host supplies tick deltas and the resolved first-frame cap; no wall clock
/// unit or original global frame-rate configuration is inferred here.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransitionClock {
    duration: u32,
    delay: u32,
    first_tick_cap: u32,
    style: u8,
    first_tick: bool,
    elapsed: u32,
    delay_elapsed: u32,
    phase: TransitionClockPhase,
}

impl TransitionClock {
    pub fn new(duration: u32, delay: u32, first_tick_cap: u32) -> Self {
        Self::with_style(duration, delay, first_tick_cap, 0)
    }

    pub(crate) fn with_style(duration: u32, delay: u32, first_tick_cap: u32, style: u8) -> Self {
        Self {
            duration: duration.max(1),
            delay,
            first_tick_cap,
            style,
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
        let p = f64::from(self.elapsed) / f64::from(self.duration);
        use std::f64::consts::{FRAC_PI_2, PI};
        // Native 4280B0 applies 4E99F0 to the active clock ratio.
        let eased = match self.style {
            0 => p,
            1 => 1.0 + (p * FRAC_PI_2 - FRAC_PI_2).sin(),
            2 => (p * FRAC_PI_2).sin(),
            3 => (1.0 + (p * PI - FRAC_PI_2).sin()) * 0.5,
            _ => 1.0,
        };
        eased as f32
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

#[cfg(test)]
mod tests {
    use super::TransitionClock;

    #[test]
    fn native_styles_ease_without_changing_completion() {
        for (style, expected) in [0.5_f32, 0.29289322, 0.70710677, 0.5]
            .into_iter()
            .enumerate()
        {
            let mut clock = TransitionClock::with_style(400, 0, 200, style as u8);
            clock.advance(200);
            assert_eq!(clock.progress(), expected);
            clock.advance(200);
            assert_eq!(clock.progress(), 1.0);
        }
    }
}

/// Native named-timer payload (+20, +24, +28), distinct from transition clocks.
/// A pool must remove the timer and enqueue event 2 when `advance` returns true.
/// This value alone does not manage names, registration, or script resumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimerClock {
    pub running: bool,
    pub duration_ticks: u32,
    pub elapsed_ticks: u32,
}

/// Factors observed in opcode 12. Normal explicitly multiplies by 1.0; skipping
/// scaling entirely is different for durations that lose precision in f32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerScale {
    Normal,
    Fast,
    Fastest,
}

impl TimerClock {
    pub fn new(duration_ticks: u32) -> Self {
        Self {
            running: true,
            duration_ticks,
            elapsed_ticks: 0,
        }
    }

    /// 4F6ED6..4F6EF8. No transition-style first-frame cap or saturating add.
    /// An inactive restored payload also expires on its next pool update.
    pub fn advance(&mut self, delta: u32) -> bool {
        if self.running {
            self.elapsed_ticks = self.elapsed_ticks.wrapping_add(delta);
            if self.elapsed_ticks >= self.duration_ticks {
                self.running = false;
            }
        }
        !self.running
    }

    /// 4F6D2A..4F6D50: scale total duration; preserve elapsed and running state.
    /// Native conversion returns the low word of the truncated integer. Known
    /// factors are <= 1; u32::MAX rounds to 2^32 in f32, then wraps to zero.
    pub fn scale_duration(&mut self, scale: TimerScale) {
        let factor = match scale {
            TimerScale::Normal => 1.0,
            TimerScale::Fast => 0.33,
            TimerScale::Fastest => 0.000001,
        };
        self.duration_ticks = ((self.duration_ticks as f32 * factor) as u64) as u32;
    }
}

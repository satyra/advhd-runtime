//! Native 1.9.9.10 sound-start level, delay and fade-in arithmetic.
//! The caller must leave PCM untouched until `ready`, then start the voice at
//! that tick. This state does not issue device or WS2 completion events.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartEnvelopeError {
    UnsupportedConfigVolume(u16),
    UnsupportedLevel(i16),
    NegativeFadeTicks(i32),
    NegativeDelayTicks(i32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartEnvelopeTick {
    pub ready: bool,
    pub gain: f32,
    pub fade_finished: bool,
}

#[derive(Debug, Clone)]
pub struct StartEnvelope {
    requested_at: u32,
    fade_ticks: u32,
    delay_ticks: u32,
    base_volume: u16,
    started_at: Option<u32>,
}

impl StartEnvelope {
    /// Ticks are decoded milliseconds. Config volume is the Lua integer in
    /// thousandths; script level is 0..10. Negative durations remain unsupported.
    pub fn new(
        requested_at: u32,
        fade_ticks: i32,
        delay_ticks: i32,
        config_volume: u16,
        level: i16,
    ) -> Result<Self, StartEnvelopeError> {
        if config_volume > 1000 {
            return Err(StartEnvelopeError::UnsupportedConfigVolume(config_volume));
        }
        if !(0..=10).contains(&level) {
            return Err(StartEnvelopeError::UnsupportedLevel(level));
        }
        if fade_ticks < 0 {
            return Err(StartEnvelopeError::NegativeFadeTicks(fade_ticks));
        }
        if delay_ticks < 0 {
            return Err(StartEnvelopeError::NegativeDelayTicks(delay_ticks));
        }
        // Original 4EB87F..4EB8AB: divide as f64, multiply, then truncate.
        let base_volume = (f64::from(config_volume) / 10.0 * f64::from(level)) as u16;
        Ok(Self {
            requested_at,
            fade_ticks: fade_ticks as u32,
            delay_ticks: delay_ticks as u32,
            base_volume,
            started_at: None,
        })
    }

    /// Native voice +110, suitable as the base for a later normal fade-out.
    pub fn base_volume(&self) -> u16 {
        self.base_volume
    }

    /// Absolute wrapping millisecond clock. The first ready tick establishes
    /// actual playback/fade start, including when a delayed host wakes late.
    pub fn tick(&mut self, now: u32) -> StartEnvelopeTick {
        let start = match self.started_at {
            Some(start) => start,
            None => {
                if now.wrapping_sub(self.requested_at) < self.delay_ticks {
                    return StartEnvelopeTick {
                        ready: false,
                        gain: 0.0,
                        fade_finished: false,
                    };
                }
                self.started_at = Some(now);
                now
            }
        };
        let elapsed = now.wrapping_sub(start).min(self.fade_ticks);
        let level = if self.fade_ticks == 0 {
            u32::from(self.base_volume)
        } else {
            // Original positive phase at 4F156E..4F17AE truncates before f32.
            (f64::from(elapsed) * (f64::from(self.base_volume) / f64::from(self.fade_ticks))) as u32
        };
        StartEnvelopeTick {
            ready: true,
            gain: level as f32 / 1000.0,
            fade_finished: elapsed == self.fade_ticks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_original_volume_and_positive_fade_observations() {
        // Original 4EB87F..4EB8AB, round57-sound-envelope-evidence.json.
        for (volume, level, expected) in [
            (333, 5, 166),
            (333, 8, 266),
            (333, 10, 333),
            (800, 5, 400),
            (800, 8, 640),
            (1000, 5, 500),
            (1000, 8, 800),
        ] {
            assert_eq!(
                StartEnvelope::new(0, 0, 0, volume, level)
                    .unwrap()
                    .base_volume(),
                expected
            );
        }
        // Original 4F156E..4F17AE, phase=+1, clock start=FFFFFFF0.
        for (duration, base, elapsed, bits, phase) in [
            (1, 333, 0, 0, 1),
            (1, 333, 1, 1051361018, 0),
            (1, 333, 2, 1051361018, 0),
            (3, 333, 1, 1038308344, 1),
            (3, 333, 2, 1046696952, 1),
            (3, 333, 3, 1051361018, 0),
            (3, 500, 1, 1042938855, 1),
            (3, 500, 2, 1051361018, 1),
            (3, 500, 3, 1056964608, 0),
            (1500, 333, 1, 0, 1),
            (1500, 333, 750, 1042938855, 1),
            (1500, 333, 1499, 1051327463, 1),
            (1500, 333, 1500, 1051361018, 0),
            (1500, 500, 0, 0, 1),
            (1500, 500, 1, 0, 1),
            (1500, 500, 750, 1048576000, 1),
            (1500, 500, 1499, 1056931054, 1),
            (1500, 500, 1500, 1056964608, 0),
            (1500, 500, 1501, 1056964608, 0),
        ] {
            let mut envelope = StartEnvelope::new(0xfffffff0, duration, 0, base, 10).unwrap();
            envelope.tick(0xfffffff0);
            let tick = envelope.tick(0xfffffff0u32.wrapping_add(elapsed));
            assert!(tick.ready);
            assert_eq!(tick.gain.to_bits(), bits, "{duration}/{base}/{elapsed}");
            assert_eq!(tick.fade_finished, phase == 0);
        }
    }

    #[test]
    fn delay_waits_and_fade_begins_at_actual_start() {
        let mut envelope = StartEnvelope::new(0xfffffff0, 1500, 500, 1000, 5).unwrap();
        // Original delay comparison: elapsed 0/499 pending, 500/501 ready.
        for elapsed in [0, 499] {
            let tick = envelope.tick(0xfffffff0u32.wrapping_add(elapsed));
            assert!(!tick.ready);
            assert_eq!(tick.gain, 0.0);
        }
        let start = 0xfffffff0u32.wrapping_add(501);
        assert_eq!(envelope.tick(start).gain, 0.0);
        assert_eq!(envelope.tick(start + 750).gain, 0.25);
        assert!(envelope.tick(start + 1500).fade_finished);

        let mut delayed = StartEnvelope::new(1000, 0, 500, 1000, 8).unwrap();
        assert!(!delayed.tick(1499).ready);
        assert_eq!(
            delayed.tick(1500),
            StartEnvelopeTick {
                ready: true,
                gain: 0.8,
                fade_finished: true,
            }
        );
    }

    #[test]
    fn rejects_unverified_duration_and_volume_inputs() {
        assert!(matches!(
            StartEnvelope::new(0, -1, 0, 1000, 5),
            Err(StartEnvelopeError::NegativeFadeTicks(-1))
        ));
        assert!(matches!(
            StartEnvelope::new(0, 0, -1, 1000, 5),
            Err(StartEnvelopeError::NegativeDelayTicks(-1))
        ));
        assert!(matches!(
            StartEnvelope::new(0, 0, 0, 1001, 5),
            Err(StartEnvelopeError::UnsupportedConfigVolume(1001))
        ));
        assert!(matches!(
            StartEnvelope::new(0, 0, 0, 1000, 11),
            Err(StartEnvelopeError::UnsupportedLevel(11))
        ));
        assert!(matches!(
            StartEnvelope::new(0, 0, 0, 1000, -1),
            Err(StartEnvelopeError::UnsupportedLevel(-1))
        ));
    }
}

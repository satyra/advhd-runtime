//! Native 1.9.9.10 normal fade-out arithmetic (4F156E..4F17AE).
//! This is gain state, not device completion, PCM mixing or slot ownership.
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeError {
    UnsupportedVolume(u16),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FadeTick {
    pub gain: f32,
    pub finished: bool,
}

#[derive(Clone)]
pub struct FadeOut {
    start: u32,
    duration: NonZeroU32,
    volume: u16,
}
impl FadeOut {
    /// Volume is the native integer value at voice +110, in thousandths.
    /// This subset assumes it remains unchanged while this fade is active.
    pub fn new(start: u32, duration: NonZeroU32, volume: u16) -> Result<Self, FadeError> {
        if volume > 1000 {
            return Err(FadeError::UnsupportedVolume(volume));
        }
        Ok(Self {
            start,
            duration,
            volume,
        })
    }
    /// Absolute wrapping millisecond tick, as returned by native 4F79A0.
    /// A finished fade must be retired by the owner, just as native phase=0.
    pub fn tick(&self, now: u32) -> FadeTick {
        let duration = self.duration.get();
        let elapsed = now.wrapping_sub(self.start).min(duration);
        // Preserve native operation order: base/duration, then elapsed product,
        // truncate to integer BEFORE subtracting, then f32 / 1000.
        let decrement =
            (f64::from(elapsed) * (f64::from(self.volume) / f64::from(duration))) as u32;
        let level = u32::from(self.volume) - decrement;
        FadeTick {
            gain: level as f32 / 1000.0,
            finished: elapsed == duration,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_fade_arithmetic_and_wrapping_clock() {
        for line in
            include_str!("../../../tests/compatibility/ws2-audio-stop-gain-evidence.txt").lines()
        {
            let v: Vec<u32> = line
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            let fade =
                FadeOut::new(0xfffffff0, NonZeroU32::new(v[0]).unwrap(), v[1] as u16).unwrap();
            let tick = fade.tick(0xfffffff0u32.wrapping_add(v[2]));
            assert_eq!(tick.gain.to_bits(), v[3], "{line}");
            assert_eq!(tick.finished, v[4] == 0, "{line}");
            assert_eq!(tick.finished, v[5] == 2, "{line}");
        }
    }
    #[test]
    fn volume_contract_and_quantization() {
        assert!(matches!(
            FadeOut::new(0, NonZeroU32::new(500).unwrap(), 1001),
            Err(FadeError::UnsupportedVolume(1001))
        ));
        let fade = FadeOut::new(0, NonZeroU32::new(3).unwrap(), 1).unwrap();
        assert_eq!(fade.tick(2).gain, 0.001);
        assert_eq!(
            fade.tick(3),
            FadeTick {
                gain: 0.0,
                finished: true
            }
        );
    }
}

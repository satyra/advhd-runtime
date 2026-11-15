use crate::{TransitionClock, TransitionClockPhase};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AnimationCurve {
    Linear,
    Accelerating,
    Decelerating,
    Smooth,
}

impl TryFrom<u8> for AnimationCurve {
    type Error = u8;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Linear),
            1 => Ok(Self::Accelerating),
            2 => Ok(Self::Decelerating),
            3 => Ok(Self::Smooth),
            _ => Err(value),
        }
    }
}

impl AnimationCurve {
    fn evaluate(self, ratio: f64) -> f64 {
        use std::f64::consts::{FRAC_PI_2, PI};
        match self {
            Self::Linear => ratio,
            Self::Accelerating => (ratio * FRAC_PI_2 - FRAC_PI_2).sin() + 1.0,
            Self::Decelerating => (ratio * FRAC_PI_2).sin(),
            Self::Smooth => ((ratio * PI - FRAC_PI_2).sin() + 1.0) * 0.5,
        }
    }
}

/// One started, nonrepeating scalar track. Queueing, property application and
/// completion events belong to the animation manager and are not implied here.
/// Native 427FE0 returns an incremental displacement, not an absolute position.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct OneShotAnimationScalar {
    clock: TransitionClock,
    duration: u32,
    curve: AnimationCurve,
    target: f32,
    accumulated: f32,
}

impl OneShotAnimationScalar {
    pub fn new(
        curve: AnimationCurve,
        target: f32,
        duration: u32,
        delay: u32,
        first_tick_cap: u32,
    ) -> Self {
        Self {
            clock: TransitionClock::new(duration, delay, first_tick_cap),
            duration: duration.max(1),
            curve,
            target,
            accumulated: 0.0,
        }
    }

    pub fn phase(&self) -> TransitionClockPhase {
        self.clock.phase()
    }
    pub fn accumulated(&self) -> f32 {
        self.accumulated
    }

    pub fn advance(&mut self, delta: u32) -> f32 {
        let phase = self.clock.advance(delta);
        let next = if phase == TransitionClockPhase::Finished {
            self.target
        } else {
            // Preserve the original f64 curve/product then f32 rounding before
            // subtraction. Do not replace this with f32 interpolation or FMA.
            (self
                .curve
                .evaluate(f64::from(self.clock.elapsed()) / f64::from(self.duration))
                * f64::from(self.target)) as f32
        };
        if phase == TransitionClockPhase::Finished && self.accumulated == next {
            return 0.0;
        }
        let displacement = next - self.accumulated;
        self.accumulated = next;
        displacement
    }
}

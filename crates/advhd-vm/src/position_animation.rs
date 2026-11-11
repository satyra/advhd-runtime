use crate::{AnimationCurve, OneShotAnimationScalar, TransitionClockPhase};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub struct PositionAnimationSegment {
    pub displacement: [f32; 2],
    pub curve: AnimationCurve,
    pub duration: u32,
    pub delay: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionAnimationError {
    AlreadyRunning,
    MissingName,
    UnsupportedHistoryLimit(i16),
}

#[derive(Clone, Copy)]
struct ScalarSegment {
    displacement: f32,
    curve: AnimationCurve,
    duration: u32,
    delay: u32,
}

#[derive(Default, Clone)]
struct ScalarTrack {
    segments: Vec<ScalarSegment>,
    next_segment: usize,
    active: Option<OneShotAnimationScalar>,
    started: bool,
}

impl ScalarTrack {
    fn advance(&mut self, value: &mut f32, delta: u32, first_tick_cap: u32) -> bool {
        if !self.started {
            return false;
        }
        let Some(segment) = self.segments.get(self.next_segment) else {
            return true;
        };
        let track = self.active.get_or_insert_with(|| {
            OneShotAnimationScalar::new(
                segment.curve,
                segment.displacement,
                segment.duration,
                segment.delay,
                first_tick_cap,
            )
        });
        *value += track.advance(delta);
        if track.phase() == TransitionClockPhase::Finished {
            self.active = None;
            // The next segment starts on the next frame, discarding overshoot.
            self.next_segment += 1;
        }
        self.next_segment == self.segments.len()
    }
}

#[derive(Default, Clone)]
struct NamedPositionAnimation {
    channels: BTreeMap<usize, ScalarTrack>,
    running: bool,
    remaining_replays: u16,
}

/// Layer alpha, position/scale XY, and finite whole-sequence replays.
/// A disjoint channel can be staged during a nonrepeating sequence and
/// started without resetting the active channels.
#[derive(Default, Clone)]
pub struct PositionAnimationBank {
    named: BTreeMap<Vec<u16>, NamedPositionAnimation>,
}

impl PositionAnimationBank {
    pub fn is_running(&self) -> bool {
        self.named.values().any(|animation| animation.running)
    }

    /// This bank never enables or captures native 0x68-byte history snapshots.
    /// The verified zero setter preserves that invariant. Nonzero/negative
    /// limits require the full snapshot producer and are explicitly unsupported.
    pub fn set_history_limit(&mut self, limit: i16) -> Result<(), PositionAnimationError> {
        if limit != 0 {
            return Err(PositionAnimationError::UnsupportedHistoryLimit(limit));
        }
        Ok(())
    }

    pub fn register(
        &mut self,
        name: Vec<u16>,
        segment: PositionAnimationSegment,
    ) -> Result<(), PositionAnimationError> {
        self.register_channels(
            name,
            1,
            &segment.displacement,
            segment.curve,
            segment.duration,
            segment.delay,
        )
    }
    pub(crate) fn register_channels(
        &mut self,
        name: Vec<u16>,
        first_channel: usize,
        displacements: &[f32],
        curve: AnimationCurve,
        duration: u32,
        delay: u32,
    ) -> Result<(), PositionAnimationError> {
        let animation = self.named.entry(name).or_default();
        if animation.running
            && (animation.remaining_replays != 0
                || (first_channel..first_channel + displacements.len()).any(|channel| {
                    animation
                        .channels
                        .get(&channel)
                        .is_some_and(|track| track.started)
                }))
        {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        for (channel, &displacement) in (first_channel..).zip(displacements) {
            animation
                .channels
                .entry(channel)
                .or_default()
                .segments
                .push(ScalarSegment {
                    displacement,
                    curve,
                    duration,
                    delay,
                });
        }
        Ok(())
    }
    /// Nonzero override counts additional complete sequence replays.
    pub fn check_start(&self, name: &[u16]) -> Result<(), PositionAnimationError> {
        self.check_start_with_replays(name, 0)
    }

    pub(crate) fn check_start_with_replays(
        &self,
        name: &[u16],
        replays: u16,
    ) -> Result<(), PositionAnimationError> {
        let animation = self
            .named
            .get(name)
            .ok_or(PositionAnimationError::MissingName)?;
        if animation.running
            && (replays != 0
                || animation.remaining_replays != 0
                || animation.channels.values().all(|track| track.started))
        {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        Ok(())
    }
    pub fn start(&mut self, name: &[u16], replays: u16) -> Result<(), PositionAnimationError> {
        self.check_start_with_replays(name, replays)?;
        let animation = self.named.get_mut(name).unwrap();
        for track in animation.channels.values_mut() {
            track.started = true;
        }
        animation.remaining_replays = replays;
        animation.running = true;
        Ok(())
    }
    pub fn contains(&self, name: &[u16]) -> bool {
        self.named.contains_key(name)
    }
    /// Apply increments in name/channel order, retaining f32 rounding per write.
    /// Return completed names for the caller's event queue, not wait release.
    pub fn advance(
        &mut self,
        position: &mut [f32; 3],
        delta: u32,
        first_tick_cap: u32,
    ) -> Vec<Vec<u16>> {
        assert!(
            self.named.values().all(|animation| animation
                .channels
                .keys()
                .all(|channel| matches!(channel, 1 | 2))),
            "use advance_layer for non-position channels"
        );
        let mut vectors = [*position, [0.0; 3], [0.0; 3]];
        let completed = self.advance_layer(&mut vectors, &mut 0.0, delta, first_tick_cap);
        *position = vectors[0];
        completed
    }
    pub(crate) fn advance_layer(
        &mut self,
        vectors: &mut [[f32; 3]; 3],
        alpha: &mut f32,
        delta: u32,
        first_tick_cap: u32,
    ) -> Vec<Vec<u16>> {
        let [[x, y, _], _, [scale_x, scale_y, _]] = vectors;
        let values = [alpha, x, y, scale_x, scale_y];
        let mut completed = vec![];
        for (name, animation) in &mut self.named {
            if !animation.running {
                continue;
            }
            let mut finished = true;
            for (&channel, track) in &mut animation.channels {
                finished &= track.advance(values[channel], delta, first_tick_cap);
            }
            if finished {
                if animation.remaining_replays != 0 {
                    animation.remaining_replays -= 1;
                    for track in animation.channels.values_mut() {
                        track.next_segment = 0;
                    }
                } else {
                    completed.push(name.clone());
                }
            }
        }
        for name in &completed {
            self.named.remove(name);
        }
        completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting_staged_alpha_keeps_running_position_progress() {
        let mut bank = PositionAnimationBank::default();
        let name = vec![65];
        let mut vectors = [[0.0; 3]; 3];
        let mut alpha = 1.0;
        bank.register_channels(
            name.clone(),
            1,
            &[-400.0, 0.0],
            AnimationCurve::Linear,
            60_000,
            0,
        )
        .unwrap();
        bank.start(&name, 0).unwrap();
        bank.advance_layer(&mut vectors, &mut alpha, 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, 1984, 16);
        bank.register_channels(name.clone(), 0, &[-1.0], AnimationCurve::Linear, 4_000, 0)
            .unwrap();
        bank.advance_layer(&mut vectors, &mut alpha, 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, 984, 16);
        assert_eq!(vectors[0][0], -20.0);
        assert_eq!(alpha, 1.0);
        bank.start(&name, 0).unwrap();
        bank.advance_layer(&mut vectors, &mut alpha, 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, 1984, 16);
        assert!((vectors[0][0] - -33.333_332).abs() < 0.000_01);
        assert_eq!(alpha, 0.5);
        assert!(bank.contains(&name));
    }
}

use crate::{AnimationCurve, OneShotAnimationScalar, TransitionClockPhase};
use std::collections::{BTreeMap, VecDeque};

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
    MixedVectorTarget,
    MissingName,
    UnsupportedHistoryLimit(i16),
}

#[derive(Default, Clone)]
struct NamedPositionAnimation {
    vector: usize,
    segments: Vec<PositionAnimationSegment>,
    queue: VecDeque<PositionAnimationSegment>,
    active: Option<[OneShotAnimationScalar; 2]>,
    running: bool,
    remaining_replays: u16,
}

/// Paired position/scale XY channels and finite whole-sequence replay subset.
/// Register/start while running is not modeled. No hidden script wait release.
#[derive(Default, Clone)]
pub struct PositionAnimationBank {
    named: BTreeMap<Vec<u16>, NamedPositionAnimation>,
}

impl PositionAnimationBank {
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
        self.register_vector(name, segment, 0)
    }
    pub(crate) fn register_vector(
        &mut self,
        name: Vec<u16>,
        segment: PositionAnimationSegment,
        vector: usize,
    ) -> Result<(), PositionAnimationError> {
        let animation = self.named.entry(name).or_default();
        if !animation.segments.is_empty() && animation.vector != vector {
            return Err(PositionAnimationError::MixedVectorTarget);
        }
        if animation.running {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        animation.vector = vector;
        animation.segments.push(segment);
        Ok(())
    }
    /// Nonzero override counts additional complete sequence replays.
    pub fn check_start(&self, name: &[u16]) -> Result<(), PositionAnimationError> {
        let animation = self
            .named
            .get(name)
            .ok_or(PositionAnimationError::MissingName)?;
        if animation.running {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        Ok(())
    }
    pub fn start(&mut self, name: &[u16], replays: u16) -> Result<(), PositionAnimationError> {
        let animation = self
            .named
            .get_mut(name)
            .ok_or(PositionAnimationError::MissingName)?;
        if animation.running {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        animation.queue = animation.segments.iter().copied().collect();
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
        let mut vectors = [*position, [0.0; 3], [0.0; 3]];
        assert!(
            self.named.values().all(|a| a.vector == 0),
            "use advance_vectors for scale tracks"
        );
        let completed = self.advance_vectors(&mut vectors, delta, first_tick_cap);
        *position = vectors[0];
        completed
    }
    pub(crate) fn advance_vectors(
        &mut self,
        vectors: &mut [[f32; 3]; 3],
        delta: u32,
        first_tick_cap: u32,
    ) -> Vec<Vec<u16>> {
        let mut completed = vec![];
        for (name, animation) in &mut self.named {
            if !animation.running {
                continue;
            }
            if animation.active.is_none() {
                let segment = animation
                    .queue
                    .pop_front()
                    .expect("running animation has a queued segment");
                animation.active = Some(segment.displacement.map(|value| {
                    OneShotAnimationScalar::new(
                        segment.curve,
                        value,
                        segment.duration,
                        segment.delay,
                        first_tick_cap,
                    )
                }));
            }
            let tracks = animation.active.as_mut().unwrap();
            for (position, track) in vectors[animation.vector][..2]
                .iter_mut()
                .zip(tracks.iter_mut())
            {
                *position += track.advance(delta);
            }
            if tracks
                .iter()
                .all(|track| track.phase() == TransitionClockPhase::Finished)
            {
                animation.active = None;
                // Next segment starts without consuming this frame's overshoot.
                if animation.queue.is_empty() {
                    if animation.remaining_replays != 0 {
                        animation.remaining_replays -= 1;
                        animation.queue = animation.segments.iter().copied().collect();
                    } else {
                        completed.push(name.clone());
                    }
                }
            }
        }
        for name in &completed {
            self.named.remove(name);
        }
        completed
    }
}

use crate::{AnimationCurve, OneShotAnimationScalar, TransitionClockPhase};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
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
    UnsupportedInterrupt,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct ScalarSegment {
    displacement: f32,
    curve: AnimationCurve,
    duration: u32,
    delay: u32,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct ScalarTrack {
    segments: Vec<ScalarSegment>,
    replay_segments: usize,
    next_segment: usize,
    active: Option<OneShotAnimationScalar>,
    started: bool,
    looping: Option<LoopProgress>,
    finish_requested: bool,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct LoopProgress {
    elapsed: u32,
    cumulative: f32,
    first_tick_seen: bool,
}

impl ScalarTrack {
    fn advance(&mut self, value: &mut f32, delta: u32, first_tick_cap: u32) -> bool {
        if !self.started {
            return false;
        }
        let Some(segment) = self.segments.get(self.next_segment) else {
            return true;
        };
        if self.finish_requested {
            *value += segment.displacement
                - self.active.as_ref().map_or_else(
                    || {
                        self.looping
                            .as_ref()
                            .map_or(0.0, |progress| progress.cumulative)
                    },
                    OneShotAnimationScalar::accumulated,
                );
            self.active = None;
            self.next_segment += 1;
            return self.next_segment == self.segments.len();
        }
        if let Some(progress) = &mut self.looping {
            let step = if progress.first_tick_seen {
                delta
            } else {
                delta.min(first_tick_cap)
            };
            progress.first_tick_seen = true;
            let total = u64::from(progress.elapsed) + u64::from(step);
            let period = u64::from(segment.duration);
            progress.elapsed = if total == 0 {
                0
            } else {
                ((total - 1) % period + 1) as u32
            };
            let cumulative = (f64::from(progress.elapsed) / f64::from(segment.duration)
                * f64::from(segment.displacement)) as f32;
            *value += cumulative - progress.cumulative;
            progress.cumulative = cumulative;
            return false;
        }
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

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct NamedPositionAnimation {
    channels: BTreeMap<usize, ScalarTrack>,
    running: bool,
    /// -1 repeats the whole named sequence indefinitely.
    remaining_replays: i32,
}

/// Layer alpha, position/scale XY, and finite whole-sequence replays.
/// An active sequence can accept appended segments and staged channels.
/// Replays use the tracks and segments captured at the initial start.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PositionAnimationBank {
    named: BTreeMap<Vec<u16>, NamedPositionAnimation>,
}

impl PositionAnimationBank {
    /// Single ordinary scale segment observed in the additive-flash input case.
    pub(crate) fn is_running_iyo_scale(&self, name: &[u16]) -> bool {
        self.named.get(name).is_some_and(|animation| {
            animation.running
                && animation.remaining_replays == 0
                && animation.channels.len() == 2
                && [3, 4].into_iter().all(|channel| {
                    animation.channels.get(&channel).is_some_and(|track| {
                        matches!(
                            track.segments.as_slice(),
                            [ScalarSegment {
                                displacement,
                                curve: AnimationCurve::Decelerating,
                                duration: 3000,
                                delay: 0,
                            }] if displacement.to_bits() == 0xbd4cccc0
                        )
                    })
                })
        })
    }

    /// Single ordinary position segment verified while effect38 is running.
    pub(crate) fn is_running_short_position(&self, name: &[u16]) -> bool {
        self.named.get(name).is_some_and(|animation| {
            animation.running
                && animation.remaining_replays == 0
                && animation.channels.len() == 2
                && [1, 2].into_iter().all(|channel| {
                    animation.channels.get(&channel).is_some_and(|track| {
                        matches!(
                            track.segments.as_slice(),
                            [ScalarSegment {
                                curve: AnimationCurve::Decelerating,
                                duration: 400,
                                delay: 0,
                                ..
                            }]
                        )
                    })
                })
        })
    }

    /// Both ordinary position channels from CO_01's 700ms dual-layer input.
    pub(crate) fn is_running_dual_fade_position(&self, name: &[u16]) -> bool {
        self.named.get(name).is_some_and(|animation| {
            animation.running && animation.remaining_replays == 0 && animation.channels.len() == 2
                && [(1, 0.0f32), (2, 30.0f32)].into_iter().all(|(channel, expected)| {
                    animation.channels.get(&channel).is_some_and(|track| matches!(track.segments.as_slice(),
                        [ScalarSegment { displacement, curve: AnimationCurve::Decelerating, duration: 700, delay: 0 }]
                        if *displacement == expected))
                })
        })
    }

    /// Native selected type-5 finishes one queued segment per frame through
    /// the current sequence, then restores normal timing for later replays.
    pub(crate) fn check_interrupt(&self, name: &[u16]) -> Result<(), PositionAnimationError> {
        self.named
            .get(name)
            .ok_or(PositionAnimationError::MissingName)?;
        Ok(())
    }

    pub(crate) fn interrupt(&mut self, name: &[u16]) {
        for track in self.named.get_mut(name).unwrap().channels.values_mut() {
            track.finish_requested = true;
        }
    }

    pub(crate) fn remove(&mut self, name: &[u16]) {
        self.named.remove(name);
    }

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
        if animation
            .channels
            .values()
            .any(|track| track.looping.is_some())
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

    pub(crate) fn register_looping_position(
        &mut self,
        name: Vec<u16>,
        displacements: &[f32],
        duration: u32,
    ) -> Result<(), PositionAnimationError> {
        if self.named.contains_key(&name) {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        self.register_channels(
            name.clone(),
            1,
            displacements,
            AnimationCurve::Linear,
            duration,
            0,
        )?;
        for track in self.named.get_mut(&name).unwrap().channels.values_mut() {
            track.looping = Some(LoopProgress::default());
        }
        Ok(())
    }

    pub(crate) fn is_looping(&self, name: &[u16]) -> bool {
        self.named.get(name).is_some_and(|animation| {
            animation
                .channels
                .values()
                .any(|track| track.looping.is_some())
        })
    }
    /// Nonzero override counts additional complete sequence replays.
    pub fn check_start(&self, name: &[u16]) -> Result<(), PositionAnimationError> {
        self.check_start_with_replays(name, 0)
    }

    pub(crate) fn check_start_with_replays(
        &self,
        name: &[u16],
        replays: i32,
    ) -> Result<(), PositionAnimationError> {
        let animation = self
            .named
            .get(name)
            .ok_or(PositionAnimationError::MissingName)?;
        if animation.running
            && (replays != 0
                || animation
                    .channels
                    .values()
                    .any(|track| track.looping.is_some()))
        {
            return Err(PositionAnimationError::AlreadyRunning);
        }
        Ok(())
    }
    pub fn start(&mut self, name: &[u16], replays: u16) -> Result<(), PositionAnimationError> {
        self.start_with_override(name, i32::from(replays))
    }

    pub(crate) fn start_with_override(
        &mut self,
        name: &[u16],
        replays: i32,
    ) -> Result<(), PositionAnimationError> {
        self.check_start_with_replays(name, replays)?;
        let animation = self.named.get_mut(name).unwrap();
        for track in animation.channels.values_mut() {
            if !animation.running {
                track.replay_segments = track.segments.len();
            }
            track.started = true;
        }
        if !animation.running {
            animation.remaining_replays = replays;
        }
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
        let completed =
            self.advance_layer(&mut vectors, &mut 0.0, &mut [0.0; 2], delta, first_tick_cap);
        *position = vectors[0];
        completed
    }
    pub(crate) fn advance_layer(
        &mut self,
        vectors: &mut [[f32; 3]; 3],
        alpha: &mut f32,
        mask_offset: &mut [f32; 2],
        delta: u32,
        first_tick_cap: u32,
    ) -> Vec<Vec<u16>> {
        let [[x, y, _], [rotation_x, rotation_y, rotation_z], [scale_x, scale_y, _]] = vectors;
        let values = [
            alpha, x, y, scale_x, scale_y, rotation_z, rotation_y, rotation_x,
        ];
        let mut completed = vec![];
        for (name, animation) in &mut self.named {
            if !animation.running {
                continue;
            }
            let mut finished = true;
            for (&channel, track) in &mut animation.channels {
                let value = match channel {
                    0..=7 => &mut *values[channel],
                    22..=23 => &mut mask_offset[channel - 22],
                    _ => unreachable!("channel is validated at registration"),
                };
                finished &= track.advance(value, delta, first_tick_cap);
            }
            if finished {
                if animation.remaining_replays != 0 {
                    if animation.remaining_replays > 0 {
                        animation.remaining_replays -= 1;
                    }
                    animation.channels.retain(|_, track| {
                        track.segments.truncate(track.replay_segments);
                        track.next_segment = 0;
                        track.finish_requested = false;
                        track.replay_segments != 0
                    });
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
    fn native_two_layer_replay_preserves_frame_rounding_instead_of_snapping() {
        for (interrupt, frames, expected_bits) in [
            (false, 1500, [0xc35c0196, 0x43340156]),
            (true, 811, [0xc35c002a, 0x4333ffdb]),
        ] {
            let mut banks = [
                PositionAnimationBank::default(),
                PositionAnimationBank::default(),
            ];
            let mut positions = [[-300.0, 0.0, 0.0], [300.0, 0.0, 0.0]];
            for (index, (dx, duration)) in [(40.0, 8000), (-60.0, 12000)].into_iter().enumerate() {
                banks[index]
                    .register_channels(vec![65], 1, &[dx, 0.0], AnimationCurve::Linear, duration, 0)
                    .unwrap();
                banks[index].start(&[65], 1).unwrap();
            }
            let mut notifications = [0; 2];
            for frame in 0..frames {
                if interrupt && frame == 60 {
                    for bank in &mut banks {
                        bank.interrupt(&[65]);
                    }
                }
                for index in 0..2 {
                    notifications[index] +=
                        banks[index].advance(&mut positions[index], 16, 16).len();
                }
            }
            assert_eq!(notifications, [1, 1]);
            assert_eq!(
                positions.map(|position| position[0].to_bits()),
                expected_bits
            );
        }
    }

    #[test]
    fn requested_finish_applies_remainder_on_next_frame_even_during_delay_and_clones() {
        for delay in [0, 500] {
            let mut bank = PositionAnimationBank::default();
            bank.register_channels(
                vec![65],
                1,
                &[100.0, 20.0],
                AnimationCurve::Linear,
                1000,
                delay,
            )
            .unwrap();
            bank.start(&[65], 0).unwrap();
            let mut position = [0.0; 3];
            bank.advance(&mut position, 16, 16);
            bank.advance(&mut position, 184, 16);
            assert_eq!(
                position,
                if delay == 0 {
                    [20.0, 4.0, 0.0]
                } else {
                    [0.0; 3]
                }
            );
            bank.check_interrupt(&[65]).unwrap();
            bank.interrupt(&[65]);
            let mut saved = bank.clone();
            let mut restored_position = position;
            assert_eq!(bank.advance(&mut position, 16, 16), [vec![65]]);
            assert_eq!(position, [100.0, 20.0, 0.0]);
            assert_eq!(saved.advance(&mut restored_position, 16, 16), [vec![65]]);
            assert_eq!(restored_position, position);
            assert!(bank.advance(&mut position, 16, 16).is_empty());
        }
    }

    #[test]
    fn requested_finish_fast_forwards_each_segment_then_replays_normally() {
        for replays in [0, 2, -1] {
            let mut bank = PositionAnimationBank::default();
            for displacement in [100.0, 200.0, 300.0] {
                bank.register_channels(
                    vec![65],
                    1,
                    &[displacement],
                    AnimationCurve::Linear,
                    1000,
                    0,
                )
                .unwrap();
            }
            bank.start_with_override(&[65], replays).unwrap();
            let mut position = [0.0; 3];
            bank.advance(&mut position, 16, 16);
            bank.advance(&mut position, 184, 16);
            let mut before = bank.clone();
            let mut before_position = position;
            bank.check_interrupt(&[65]).unwrap();
            bank.interrupt(&[65]);
            let mut after = bank.clone();
            let mut after_position = position;
            for expected in [100.0, 300.0, 600.0] {
                let events = bank.advance(&mut position, 16, 16);
                assert_eq!(position[0], expected);
                assert_eq!(events.len(), usize::from(replays == 0 && expected == 600.0));
                assert_eq!(after.advance(&mut after_position, 16, 16), events);
                assert_eq!(after_position, position);
            }
            if replays != 0 {
                assert!(bank.advance(&mut position, 16, 16).is_empty());
                assert!((position[0] - 601.6).abs() < 0.0001);
                for _ in 0..if replays == -1 { 3 } else { 2 } {
                    for (i, delta) in [984, 16, 984, 16, 984].into_iter().enumerate() {
                        let events = bank.advance(&mut position, delta, 16);
                        assert_eq!(
                            events.len(),
                            usize::from(replays == 2 && position[0] == 1800.0 && i == 4)
                        );
                    }
                    bank.advance(&mut position, 16, 16);
                }
                if replays == -1 {
                    assert!(bank.is_running());
                }
            }
            assert!(before.advance(&mut before_position, 16, 16).is_empty());
            assert_eq!(before_position[0], 21.6);
        }
    }

    #[test]
    fn requested_finish_ends_single_segment_infinite_repeat() {
        let mut bank = PositionAnimationBank::default();
        bank.register_looping_position(vec![65], &[100.0, 20.0], 1000)
            .unwrap();
        bank.start(&[65], 0).unwrap();
        let mut position = [0.0; 3];
        bank.advance(&mut position, 16, 16);
        bank.advance(&mut position, 184, 16);
        bank.interrupt(&[65]);
        assert_eq!(bank.advance(&mut position, 16, 16), [vec![65]]);
        assert_eq!(position, [100.0, 20.0, 0.0]);
        assert!(bank.advance(&mut position, 16, 16).is_empty());
    }

    #[test]
    fn adding_to_a_running_channel_preserves_its_clock_and_queues_the_next_segment() {
        let mut bank = PositionAnimationBank::default();
        let name = vec![65];
        let mut position = [0.0; 3];
        bank.register_channels(
            name.clone(),
            1,
            &[100.0, 0.0],
            AnimationCurve::Linear,
            1000,
            0,
        )
        .unwrap();
        bank.start(&name, 0).unwrap();
        bank.advance(&mut position, 16, 16);
        bank.advance(&mut position, 384, 16);
        bank.register_channels(
            name.clone(),
            1,
            &[-50.0, 0.0],
            AnimationCurve::Linear,
            200,
            0,
        )
        .unwrap();
        // The native zero-override start succeeds for already active channels
        // and leaves their running segment at its current time.
        bank.start(&name, 0).unwrap();
        assert!(bank.advance(&mut position, 600, 16).is_empty());
        assert_eq!(position[0], 100.0);
        assert!(bank.advance(&mut position, 100, 16).is_empty());
        assert_eq!(position[0], 96.0);
        assert_eq!(bank.advance(&mut position, 184, 16), [name]);
        assert_eq!(position[0], 50.0);
    }

    #[test]
    fn repeating_sequence_replays_only_its_original_tracks_and_segments() {
        let mut bank = PositionAnimationBank::default();
        let name = vec![65];
        let mut vectors = [[0.0; 3]; 3];
        let register = |bank: &mut PositionAnimationBank, channel, displacement, duration| {
            bank.register_channels(
                name.clone(),
                channel,
                &[displacement],
                AnimationCurve::Smooth,
                duration,
                0,
            )
            .unwrap();
        };
        register(&mut bank, 1, -5.0, 200);
        register(&mut bank, 1, 5.0, 200);
        bank.start(&name, 2).unwrap();
        for delta in [16, 104] {
            bank.advance_layer(&mut vectors, &mut 1.0, &mut [0.0; 2], delta, 16);
        }
        register(&mut bank, 1, 50.0, 300);
        register(&mut bank, 1, -50.0, 300);
        register(&mut bank, 3, -0.05, 300);
        register(&mut bank, 3, 0.05, 300);
        bank.start(&name, 0).unwrap();
        for (delta, x, sx) in [
            (16, -3.839567, -0.0003500991),
            (64, -5.0, -0.008271735),
            (200, -4.921458, -0.04945369),
            (100, -1.878275, -0.05),
            (200, 0.0, -0.0496499),
            (100, 0.3500993, -0.0337143),
            (200, 40.9356, 0.0),
            (100, 50.0, 0.0),
            (300, 49.6499, 0.0),
            (300, 0.0, 0.0),
            (300, -0.0785421, 0.0),
            (300, -5.0, 0.0),
        ] {
            assert!(bank
                .advance_layer(&mut vectors, &mut 1.0, &mut [0.0; 2], delta, 16)
                .is_empty());
            assert!((vectors[0][0] - x).abs() < 0.0001);
            assert!((vectors[2][0] - sx).abs() < 0.0001);
        }
    }

    #[test]
    fn looping_position_keeps_boundary_and_overshoot_without_completion() {
        let mut bank = PositionAnimationBank::default();
        let name = vec![65];
        let mut position = [0.0; 3];
        bank.register_looping_position(name.clone(), &[100.0, 0.0], 100)
            .unwrap();
        bank.start(&name, 0).unwrap();
        for (delta, expected) in [
            (50, 16.0),
            (184, 100.0),
            (100, 100.0),
            (16, 16.0),
            (90, 6.0),
        ] {
            assert!(bank.advance(&mut position, delta, 16).is_empty());
            assert_eq!(position[0], expected);
        }
        assert!(bank.is_running());
    }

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
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 1984, 16);
        bank.register_channels(name.clone(), 0, &[-1.0], AnimationCurve::Linear, 4_000, 0)
            .unwrap();
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 984, 16);
        assert_eq!(vectors[0][0], -20.0);
        assert_eq!(alpha, 1.0);
        bank.start(&name, 0).unwrap();
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 16, 16);
        bank.advance_layer(&mut vectors, &mut alpha, &mut [0.0; 2], 1984, 16);
        assert!((vectors[0][0] - -33.333_332).abs() < 0.000_01);
        assert_eq!(alpha, 0.5);
        assert!(bank.contains(&name));
    }
}

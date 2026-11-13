use crate::{
    GraphicKind, NamedStringError, NativeScriptVm, SceneState, ScriptStepOutcome, SessionError,
    StandardGraphic, StepOutcome, StringLimits, StringMode,
};
use advhd_script::native_pna::PnaKeyParameters;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PnaKey {
    pub frame: i16,
    pub fraction: f32,
    pub flag: bool,
}
#[derive(Debug, Default, Clone)]
pub struct PnaTrack {
    keys: Vec<PnaKey>,
    unique_frames: Vec<i16>,
    playback: Option<PnaPlayback>,
}
impl PnaTrack {
    pub fn keys(&self) -> &[PnaKey] {
        &self.keys
    }
    pub fn unique_frames(&self) -> &[i16] {
        &self.unique_frames
    }
}
#[derive(Debug, Default, Clone)]
pub struct PnaAnimationBank {
    tracks: BTreeMap<Vec<u16>, PnaTrack>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PnaKeyError {
    NonFiniteFraction,
    ReverseStartedTrack,
}
impl PnaAnimationBank {
    pub fn track(&self, name: &[u16]) -> Option<&PnaTrack> {
        self.tracks.get(name)
    }
    /// Single-track playback retains its final selected frame after completion.
    pub fn visible_frame(&self) -> Option<i16> {
        self.tracks.values().find_map(PnaTrack::current_frame)
    }

    fn reverse_unstarted(&mut self, name: &[u16]) -> Result<(), PnaKeyError> {
        if let Some(track) = self.tracks.get_mut(name) {
            if track.playback.is_some() {
                return Err(PnaKeyError::ReverseStartedTrack);
            }
            if let Some(last) = track.keys.last().copied() {
                track.keys.reverse();
                for key in &mut track.keys {
                    key.fraction = (key.fraction - last.fraction).abs();
                }
            }
        }
        Ok(())
    }
    /// Native 0x4D1120 ignores out-of-order/out-of-range keys, retaining the
    /// named track. Frame indices are checked when loading, not registration.
    /// Started tracks ignore further registration, including after completion.
    /// Non-finite fractions remain unsupported.
    pub fn register(&mut self, name: Vec<u16>, key: PnaKey) -> Result<bool, PnaKeyError> {
        if !key.fraction.is_finite() {
            return Err(PnaKeyError::NonFiniteFraction);
        }
        let track = self.tracks.entry(name).or_default();
        if track.playback.is_some()
            || !(0.0..=1.0).contains(&key.fraction)
            || track
                .keys
                .last()
                .map_or(key.fraction != 0.0, |last| last.fraction > key.fraction)
        {
            return Ok(false);
        }
        track.keys.push(key);
        if let Err(index) = track.unique_frames.binary_search(&key.frame) {
            track.unique_frames.insert(index, key.frame);
        }
        Ok(true)
    }
}

#[derive(Debug)]
pub enum PnaStepError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    Key(PnaKeyError),
    NotKey { pc: usize },
}
impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Register or reverse keys on the observed PNA animation track.
    pub fn step_pna_key<P, S, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, PnaStepError<E>> {
        self.validate_callback_instruction()
            .map_err(PnaStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(PnaStepError::Session);
        }
        let from = self.control.pc;
        if !matches!(self.location().opcode, Some(0x51 | 0x6b)) {
            return Err(PnaStepError::NotKey { pc: from });
        }
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| PnaStepError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let (layer, animation, key) = if i.opcode == 0x51 {
            let p = PnaKeyParameters::parse(i.operands).expect("validated opcode 51 layout");
            (
                p.layer,
                p.animation,
                Some(PnaKey {
                    frame: p.frame,
                    fraction: p.fraction,
                    flag: p.flag,
                }),
            )
        } else {
            let end = i.operands.iter().position(|&b| b == 0).unwrap();
            (
                &i.operands[..end],
                &i.operands[end + 1..i.operands.len() - 1],
                None,
            )
        };
        let layer = decode(layer).map_err(PnaStepError::Host)?;
        let animation = decode(animation).map_err(PnaStepError::Host)?;
        let layer = self
            .named_strings
            .resolve(&layer, StringMode::Expanded, limits)
            .map_err(PnaStepError::Name)?;
        let animation = self
            .named_strings
            .resolve(&animation, StringMode::Expanded, limits)
            .map_err(PnaStepError::Name)?;
        if let Some(layer) = scene
            .layers
            .get_mut(&layer)
            .filter(|l| l.payload.kind == GraphicKind::Pna)
        {
            let bank = layer
                .payload
                .pna
                .as_mut()
                .expect("type 2 creation initializes animation bank");
            match key {
                Some(key) => bank.register(animation, key).map(|_| ()),
                None => bank.reverse_unstarted(&animation),
            }
            .map_err(PnaStepError::Key)?;
        }
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: i.next_pc,
            opcode: i.opcode,
        }))
    }
}

#[derive(Debug, Clone)]
struct PnaPlayback {
    clock: crate::TransitionClock,
    duration: u32,
    key_index: Option<usize>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PnaPlayError {
    MissingAnimation,
    EmptyAnimation,
    UnsupportedFlags,
    MultipleTracks,
    UnsupportedParameters,
}
impl PnaTrack {
    pub fn current_key(&self) -> Option<usize> {
        self.playback.as_ref()?.key_index
    }
    pub fn current_frame(&self) -> Option<i16> {
        Some(self.keys[self.current_key()?].frame)
    }
    pub fn elapsed(&self) -> Option<u32> {
        Some(self.playback.as_ref()?.clock.elapsed())
    }
    pub fn finished(&self) -> bool {
        self.playback
            .as_ref()
            .is_some_and(|p| p.clock.phase() == crate::TransitionClockPhase::Finished)
    }
}
impl PnaAnimationBank {
    pub fn is_running(&self) -> bool {
        self.tracks.values().any(|track| {
            track
                .playback
                .as_ref()
                .is_some_and(|play| play.clock.phase() != crate::TransitionClockPhase::Finished)
        })
    }
    pub fn check_play(&self, name: &[u16]) -> Result<&[i16], PnaPlayError> {
        let track = self
            .tracks
            .get(name)
            .ok_or(PnaPlayError::MissingAnimation)?;
        if track.keys.is_empty() {
            return Err(PnaPlayError::EmptyAnimation);
        }
        if track.keys.iter().any(|k| k.flag) {
            return Err(PnaPlayError::UnsupportedFlags);
        }
        if self
            .tracks
            .iter()
            .any(|(n, t)| n.as_slice() != name && t.playback.is_some())
        {
            return Err(PnaPlayError::MultipleTracks);
        }
        Ok(&track.unique_frames)
    }
    pub fn play_once(
        &mut self,
        name: &[u16],
        duration: u32,
        delay: u32,
        first_tick_cap: u32,
    ) -> Result<(), PnaPlayError> {
        self.check_play(name)?;
        let track = self.tracks.get_mut(name).unwrap();
        let last = *track.keys.last().unwrap();
        if last.fraction < 1.0 {
            track.keys.push(PnaKey {
                frame: last.frame,
                fraction: 1.0,
                flag: false,
            });
        }
        track.playback = Some(PnaPlayback {
            clock: crate::TransitionClock::new(duration, delay, first_tick_cap),
            duration: duration.max(1),
            key_index: None,
        });
        Ok(())
    }
    /// Advances only the verified one-shot path. Completion is emitted once;
    /// the last selected frame remains available after completion.
    pub fn advance(&mut self, delta: u32) -> Vec<Vec<u16>> {
        let mut completed = Vec::new();
        for (name, track) in &mut self.tracks {
            let Some(play) = &mut track.playback else {
                continue;
            };
            let was_finished = play.clock.phase() == crate::TransitionClockPhase::Finished;
            play.clock.advance(delta);
            let finished = play.clock.phase() == crate::TransitionClockPhase::Finished;
            let index = if finished {
                track.keys.len() - 1
            } else {
                // Original computes f64 elapsed/duration then rounds to f32.
                let fraction = (f64::from(play.clock.elapsed()) / f64::from(play.duration)) as f32;
                let index = track
                    .keys
                    .iter()
                    .position(|key| key.fraction >= fraction)
                    .unwrap_or(0);
                if track.keys[index].fraction == fraction {
                    index
                } else {
                    index.saturating_sub(1)
                }
            };
            play.key_index = Some(index);
            if finished && !was_finished {
                completed.push(name.clone());
            }
        }
        completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_preserves_frame_resources_and_native_key_spacing() {
        let mut bank = PnaAnimationBank::default();
        let name = [97];
        for (frame, fraction) in [(0, 0.0), (29, 0.935), (30, 0.968)] {
            bank.register(
                name.to_vec(),
                PnaKey {
                    frame,
                    fraction,
                    flag: false,
                },
            )
            .unwrap();
        }
        bank.reverse_unstarted(&name).unwrap();
        let track = bank.track(&name).unwrap();
        assert_eq!(track.unique_frames(), [0, 29, 30]);
        assert_eq!(track.keys()[0].frame, 30);
        assert_eq!(track.keys()[0].fraction, 0.0);
        assert_eq!(track.keys()[1].frame, 29);
        assert_eq!(track.keys()[1].fraction, 0.032999992_f32);
        assert_eq!(track.keys()[2].frame, 0);
        assert_eq!(track.keys()[2].fraction, 0.968);
        bank.play_once(&name, 240, 0, 16).unwrap();
        bank.advance(0);
        assert_eq!(bank.visible_frame(), Some(30));
    }
}

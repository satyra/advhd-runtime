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
}
impl PnaAnimationBank {
    pub fn track(&self, name: &[u16]) -> Option<&PnaTrack> {
        self.tracks.get(name)
    }
    /// Single-track playback retains its final selected frame after completion.
    pub fn visible_frame(&self) -> Option<i16> {
        self.tracks.values().find_map(PnaTrack::current_frame)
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
    pub fn step_pna_key<P, S, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, PnaStepError<E>> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(PnaStepError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x51) {
            return Err(PnaStepError::NotKey { pc: from });
        }
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| PnaStepError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = PnaKeyParameters::parse(i.operands).expect("validated opcode 51 layout");
        let layer = decode(p.layer).map_err(PnaStepError::Host)?;
        let animation = decode(p.animation).map_err(PnaStepError::Host)?;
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
            layer
                .payload
                .pna
                .as_mut()
                .expect("type 2 creation initializes animation bank")
                .register(
                    animation,
                    PnaKey {
                        frame: p.frame,
                        fraction: p.fraction,
                        flag: p.flag,
                    },
                )
                .map_err(PnaStepError::Key)?;
        }
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: i.next_pc,
            opcode: 0x51,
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
    UnsupportedDeferredFrames,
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
        if track.unique_frames.len() >= 15 {
            return Err(PnaPlayError::UnsupportedDeferredFrames);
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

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
#[derive(Debug, Default)]
pub struct PnaTrack {
    keys: Vec<PnaKey>,
    unique_frames: Vec<i16>,
}
impl PnaTrack {
    pub fn keys(&self) -> &[PnaKey] {
        &self.keys
    }
    pub fn unique_frames(&self) -> &[i16] {
        &self.unique_frames
    }
}
#[derive(Debug, Default)]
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
    /// Native 0x4D1120 ignores out-of-order/out-of-range keys, retaining the
    /// named track. Frame indices are checked when loading, not registration.
    /// Running-track edits and non-finite fractions are not supported yet.
    pub fn register(&mut self, name: Vec<u16>, key: PnaKey) -> Result<bool, PnaKeyError> {
        if !key.fraction.is_finite() {
            return Err(PnaKeyError::NonFiniteFraction);
        }
        let track = self.tracks.entry(name).or_default();
        if !(0.0..=1.0).contains(&key.fraction)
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
        if self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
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

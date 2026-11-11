use crate::{
    GraphicKind, GraphicsHost, NamedStringError, NativeScriptVm, PnaPlayError, SceneState,
    ScriptStepOutcome, SessionError, StandardGraphic, StepOutcome, StringLimits, StringMode,
};
use advhd_script::native_pna::PnaPlayParameters;
use std::collections::VecDeque;

/// Validates referenced child records and initializes them up front for eager
/// playback. Deferred playback initializes selected children during presentation.
/// Return measured preparation ticks, which the native startup adds to its delay.
pub trait PnaAnimationHost: GraphicsHost {
    fn prepare_pna_frames(
        &mut self,
        payload: &mut Self::Payload,
        frames: &[i16],
        deferred: bool,
    ) -> Result<u32, Self::Error>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct PnaEvent {
    layer: Vec<u16>,
    animation: Vec<u16>,
}
#[derive(Clone)]
pub(crate) struct PnaWait {
    event: PnaEvent,
    accepts_input: bool,
}
#[derive(Default, Clone)]
pub(crate) struct PnaSession {
    pub(crate) waiting: Option<PnaWait>,
    events: VecDeque<PnaEvent>,
}
#[derive(Debug)]
pub enum PnaPlaybackError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    Play(PnaPlayError),
    NotPlayback { pc: usize },
}
impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Nonnegative duration, non-repeating playback, modes 0 through 2,
    /// empty callback, and keys without per-key transitions. Other branches
    /// remain explicit errors. Renderer reads the track's current_frame state.
    pub fn step_pna_playback<H: PnaAnimationHost, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, S>,
        host: &mut H,
        limits: StringLimits,
        first_tick_cap: u32,
    ) -> Result<ScriptStepOutcome, PnaPlaybackError<H::Error>> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(PnaPlaybackError::Session);
        }
        let from = self.control.pc;
        if self.location().opcode != Some(0x52) {
            return Err(PnaPlaybackError::NotPlayback { pc: from });
        }
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| PnaPlaybackError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = PnaPlayParameters::parse(i.operands).expect("validated 52 layout");
        if p.repeats != 0 || p.mode > 2 || !p.callback.is_empty() {
            return Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters));
        }
        let ticks = |value: f32| {
            let scaled = value * 1000.0;
            if value.is_finite() && value >= 0.0 && scaled < 2147483648.0 {
                Ok(scaled.trunc() as u32)
            } else {
                Err(PnaPlaybackError::Play(PnaPlayError::UnsupportedParameters))
            }
        };
        let duration = ticks(p.duration)?;
        let delay = ticks(p.delay)?;
        let layer = host
            .decode_layer_name(p.layer)
            .map_err(PnaPlaybackError::Host)?;
        let animation = host
            .decode_layer_name(p.animation)
            .map_err(PnaPlaybackError::Host)?;
        let layer = self
            .named_strings
            .resolve(&layer, StringMode::Expanded, limits)
            .map_err(PnaPlaybackError::Name)?;
        let animation = self
            .named_strings
            .resolve(&animation, StringMode::Expanded, limits)
            .map_err(PnaPlaybackError::Name)?;
        if let Some(object) = scene
            .layers
            .get_mut(&layer)
            .filter(|o| o.payload.kind == GraphicKind::Pna)
        {
            let graphic = &mut object.payload;
            let bank = graphic.pna.as_mut().expect("type 2 owns animation bank");
            let frames = bank
                .check_play(&animation)
                .map_err(PnaPlaybackError::Play)?;
            let elapsed = host
                .prepare_pna_frames(&mut graphic.payload, frames, frames.len() >= 15)
                .map_err(PnaPlaybackError::Host)?;
            bank.play_once(
                &animation,
                duration,
                delay.wrapping_add(elapsed),
                first_tick_cap,
            )
            .map_err(PnaPlaybackError::Play)?;
            if p.mode != 0 {
                self.pna_session.waiting = Some(PnaWait {
                    event: PnaEvent { layer, animation },
                    accepts_input: p.mode == 2,
                });
                self.control.pc = i.next_pc;
                return Ok(ScriptStepOutcome::AnimationDispatched {
                    from,
                    to: i.next_pc,
                    batch_end: true,
                });
            }
        }
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: i.next_pc,
            opcode: 0x52,
        }))
    }
    /// Normal layer update: disabled layers do not advance their PNA manager.
    /// Events come from the clock transition, never from a host acknowledgement.
    pub fn advance_pna_animations<P, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        delta: u32,
    ) -> usize {
        let mut count = 0;
        for name in &scene.order {
            let graphic = &mut scene.layers.get_mut(name).unwrap().payload;
            if !graphic.enabled {
                continue;
            }
            if let Some(bank) = &mut graphic.pna {
                for animation in bank.advance(delta) {
                    self.pna_session.events.push_back(PnaEvent {
                        layer: name.clone(),
                        animation,
                    });
                    count += 1;
                }
            }
        }
        count
    }
    /// Original type 10 matches both names, ignoring event context. Its normal
    /// dispatcher has no type-specific cleanup. As in the native dispatcher,
    /// drain completion events before starting the next batch of script steps.
    pub fn consume_pna_events(&mut self) -> usize {
        let mut count = 0;
        while let Some(event) = self.pna_session.events.pop_front() {
            if self
                .pna_session
                .waiting
                .as_ref()
                .is_some_and(|wait| wait.event == event)
            {
                self.pna_session.waiting = None;
            }
            count += 1;
        }
        count
    }

    /// Dispatches a native input event to the current PNA wait. Type 0
    /// releases mode 2 while the animation keeps running.
    pub fn dispatch_pna_input_event(&mut self, kind: u32) -> bool {
        if kind == 0
            && self
                .pna_session
                .waiting
                .as_ref()
                .is_some_and(|wait| wait.accepts_input)
        {
            self.pna_session.waiting = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    #[test]
    fn native_type10_matches_names_and_ignores_context() {
        let p = NativeProgram::decode(&[], 1).unwrap();
        for line in include_str!("../../../tests/compatibility/ws2-pna-match-evidence.txt").lines()
        {
            let v: Vec<u32> = line
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
            vm.pna_session.waiting = Some(PnaWait {
                event: PnaEvent {
                    layer: vec![1],
                    animation: vec![2],
                },
                accepts_input: true,
            });
            vm.pna_session.events.push_back(PnaEvent {
                layer: vec![if v[0] == 1 { 1 } else { 3 }],
                animation: vec![if v[1] == 1 { 2 } else { 3 }],
            });
            assert_eq!(vm.consume_pna_events(), 1);
            assert_eq!(u32::from(vm.pna_session.waiting.is_some()), v[3]);
            assert_eq!(vm.consume_pna_events(), 0);
        }
    }
}

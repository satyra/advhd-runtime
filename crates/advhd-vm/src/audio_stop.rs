use crate::{
    NamedStringError, NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, StringLimits,
    StringMode,
};
use advhd_script::native_audio::AudioStopParameters;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStop {
    Immediate,
    Fade { ticks: u32 },
}
/// Explicit audio ownership boundary. This method must process all literal
/// substring matches, detach their name mappings, and retain in-flight fades.
/// Missing matches are a native no-op. Errors must not mutate host state.
/// Fade ticks=0 still detaches names, but does NOT stop/fade device voices.
pub trait AudioStopHost {
    type Error;
    fn decode_stop_pattern(&mut self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error>;
    /// Detach one exact slot, retaining its voice through the requested fade.
    fn fade_exact_slot(&mut self, slot: &[u16], ticks: u32) -> Result<(), Self::Error>;

    fn stop_literal_matches(
        &mut self,
        pattern: &[u16],
        request: AudioStop,
    ) -> Result<(), Self::Error>;
}
#[derive(Debug)]
pub enum AudioStopError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    NotAudioStop { pc: usize },
    UnsupportedPattern { pc: usize },
    UnsupportedTime { pc: usize, bits: u32 },
}
impl NativeScriptVm<'_, '_> {
    pub fn step_audio_stop<H: AudioStopHost>(
        &mut self,
        host: &mut H,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, AudioStopError<H::Error>> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(AudioStopError::Session);
        }
        let pc = self.control.pc;
        if !matches!(self.location().opcode, Some(0x1f | 0x29)) {
            return Err(AudioStopError::NotAudioStop { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| AudioStopError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = AudioStopParameters::parse(i.operands).expect("validated audio stop layout");
        let decoded = host
            .decode_stop_pattern(p.pattern)
            .map_err(AudioStopError::Host)?;
        let pattern = if i.opcode == 0x29 {
            self.named_strings
                .resolve(&decoded, StringMode::Expanded, limits)
                .map_err(AudioStopError::Name)?
        } else {
            decoded
        };
        if pattern
            .iter()
            .any(|&c| c > 127 || b".\\^$*+?()[]{}|".contains(&(c as u8)))
        {
            return Err(AudioStopError::UnsupportedPattern { pc });
        }
        if !p.seconds.is_finite() || (i.opcode == 0x1f && p.seconds < 0.0) {
            return Err(AudioStopError::UnsupportedTime {
                pc,
                bits: p.seconds.to_bits(),
            });
        }
        let request = if p.seconds > 0.0 {
            let ticks = p.seconds * 1000.0;
            if ticks >= 2147483648.0 {
                return Err(AudioStopError::UnsupportedTime {
                    pc,
                    bits: p.seconds.to_bits(),
                });
            }
            AudioStop::Fade {
                ticks: ticks as u32,
            }
        } else {
            AudioStop::Immediate
        };
        match (i.opcode, request) {
            (0x1f, AudioStop::Fade { ticks }) => host.fade_exact_slot(&pattern, ticks),
            _ => host.stop_literal_matches(&pattern, request),
        }
        .map_err(AudioStopError::Host)?;
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: i.opcode,
        }))
    }
}

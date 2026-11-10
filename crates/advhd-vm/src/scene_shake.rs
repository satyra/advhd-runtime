use crate::{
    NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, TransitionClock,
    TransitionClockPhase, TransitionSettings,
};
use advhd_script::native_shake::ShakeParameters;
/// Type 3 random translation, one cycle, no blocking registration.
/// Draw offsets are scoped to one draw; the native layer is reset afterwards.
#[derive(Clone)]
pub struct SceneShake {
    stage: u8,
    amplitude: [f32; 2],
    clock: TransitionClock,
}
impl SceneShake {
    pub fn new(
        stage: u8,
        amplitude: [f32; 2],
        duration: u32,
        first_tick_cap: u32,
    ) -> Result<Self, ShakeValueError> {
        if amplitude.iter().any(|v| !(0.0..2147483648.0).contains(v)) {
            return Err(ShakeValueError);
        }
        Ok(Self {
            stage,
            amplitude,
            clock: TransitionClock::new(duration, 0, first_tick_cap),
        })
    }
    pub fn elapsed(&self) -> u32 {
        self.clock.elapsed()
    }
    pub fn active(&self) -> bool {
        self.clock.phase() != TransitionClockPhase::Finished
    }
    /// True exactly once for native event 14, name %Quake%. No wait is released.
    pub fn advance(&mut self, delta: u32) -> bool {
        let was = self.active();
        self.clock.advance(delta);
        was && !self.active()
    }
    /// The adapter supplies its random source. Native uses CRT rand at draw time;
    /// deterministic test samples are not claims of matching a live random seed.
    pub fn draw_offset(&self, stage: u8, mut random: impl FnMut() -> u32) -> Option<[f32; 2]> {
        if !self.active() || stage != self.stage {
            return None;
        }
        Some(self.amplitude.map(|a| {
            let divisor = a as u32;
            if divisor == 0 {
                0.0
            } else {
                (random() % divisor) as f32 - a * 0.5
            }
        }))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShakeValueError;
#[derive(Debug)]
pub enum ShakeError {
    Session(SessionError),
    NotShake { pc: usize },
    UnsupportedParameters { pc: usize },
}
impl NativeScriptVm<'_, '_> {
    pub fn step_scene_shake(
        &mut self,
        settings: TransitionSettings,
    ) -> Result<ScriptStepOutcome, ShakeError> {
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(ShakeError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x67) {
            return Err(ShakeError::NotShake { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| ShakeError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = ShakeParameters::parse(i.operands).expect("validated 67 layout");
        let duration = p.seconds * 1000.0;
        if settings.speed != 0
            || p.kind != 3
            || p.repeats != 0
            || p.wait_mode != 0
            || p.values[2..] != [0.0, 0.0]
            || !(0.0..2147483648.0).contains(&duration)
        {
            return Err(ShakeError::UnsupportedParameters { pc });
        }
        let shake = SceneShake::new(
            p.stage,
            [p.values[0], p.values[1]],
            duration as u32,
            settings.first_tick_cap,
        )
        .map_err(|_| ShakeError::UnsupportedParameters { pc })?;
        self.scene_shake = Some(shake);
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: 0x67,
        }))
    }
    pub fn scene_shake(&self) -> Option<&SceneShake> {
        self.scene_shake.as_ref()
    }
    pub fn advance_scene_shake(&mut self, delta: u32) -> bool {
        self.scene_shake.as_mut().is_some_and(|s| s.advance(delta))
    }
}

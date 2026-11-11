use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, TransitionSettings};
use advhd_script::native_shake::ShakeParameters;
/// Type 3 random translation with finite repetitions.
/// Draw offsets are scoped to one draw; the native layer is reset afterwards.
#[derive(Clone)]
pub struct SceneShake {
    stage: u8,
    amplitude: [f32; 2],
    duration: u32,
    first_tick_cap: Option<u32>,
    elapsed: u32,
    remaining_repeats: u32,
    active: bool,
    waiting: bool,
}
impl SceneShake {
    pub fn new(
        stage: u8,
        amplitude: [f32; 2],
        duration: u32,
        first_tick_cap: u32,
    ) -> Result<Self, ShakeValueError> {
        Self::with_repeats(stage, amplitude, duration, first_tick_cap, 0)
    }

    fn with_repeats(
        stage: u8,
        amplitude: [f32; 2],
        duration: u32,
        first_tick_cap: u32,
        remaining_repeats: u32,
    ) -> Result<Self, ShakeValueError> {
        if amplitude.iter().any(|v| !(0.0..2147483648.0).contains(v)) {
            return Err(ShakeValueError);
        }
        Ok(Self {
            stage,
            amplitude,
            duration: duration.max(1),
            first_tick_cap: Some(first_tick_cap),
            elapsed: 0,
            remaining_repeats,
            active: true,
            waiting: false,
        })
    }
    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }
    pub fn active(&self) -> bool {
        self.active
    }
    /// True exactly once for native event 14, name %Quake%. No wait is released.
    pub fn advance(&mut self, delta: u32) -> bool {
        if !self.active {
            return false;
        }
        let delta = self
            .first_tick_cap
            .take()
            .map_or(delta, |cap| delta.min(cap));
        if delta == 0 {
            return false;
        }

        self.elapsed = self.elapsed.wrapping_add(delta);
        if self.remaining_repeats > 0 {
            // 428830 wraps strictly past the endpoint. The entire update
            // wraps even if this delta exhausts the remaining repetitions.
            if self.elapsed > self.duration {
                let wraps = (self.elapsed - 1) / self.duration;
                self.elapsed -= wraps * self.duration;
                self.remaining_repeats = self.remaining_repeats.saturating_sub(wraps);
            }
            return false;
        }

        self.elapsed = self.elapsed.min(self.duration);
        self.active = self.elapsed < self.duration;
        !self.active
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
            || self.has_pending_shake_wait()
        {
            return self.step(|_| None).map_err(ShakeError::Session);
        }
        let pc = self.control.pc;
        if !matches!(self.location().opcode, Some(0x67 | 0x68)) {
            return Err(ShakeError::NotShake { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| ShakeError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        if i.opcode == 0x68 {
            if let Some(shake) = self.scene_shake.as_mut().filter(|shake| shake.active) {
                if i.operands[0] == 0 {
                    shake.remaining_repeats = 0;
                } else {
                    shake.active = false;
                }
            }
            self.control.pc = i.next_pc;
            return Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: pc,
                to: i.next_pc,
                opcode: i.opcode,
            }));
        }
        let p = ShakeParameters::parse(i.operands).expect("validated 67 layout");
        let duration = p.seconds * 1000.0;
        if settings.speed != 0
            || p.kind != 3
            || p.repeats < 0
            || !matches!(p.wait_mode, 0 | 2)
            || (p.wait_mode == 2 && p.stage != 2)
            || p.values[2..] != [0.0, 0.0]
            || !(0.0..2147483648.0).contains(&duration)
        {
            return Err(ShakeError::UnsupportedParameters { pc });
        }
        let mut shake = SceneShake::with_repeats(
            p.stage,
            [p.values[0], p.values[1]],
            duration as u32,
            settings.first_tick_cap,
            p.repeats as u32,
        )
        .map_err(|_| ShakeError::UnsupportedParameters { pc })?;
        shake.waiting = p.wait_mode == 2;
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
    pub fn has_pending_shake_wait(&self) -> bool {
        self.scene_shake.as_ref().is_some_and(|shake| shake.waiting)
    }
    pub fn consume_scene_shake_completion(&mut self) -> bool {
        let Some(shake) = self.scene_shake.as_mut() else {
            return false;
        };
        if !shake.waiting || shake.active {
            return false;
        }
        shake.waiting = false;
        true
    }
}

use crate::{NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome, TransitionSettings};
use advhd_script::native_shake::ShakeParameters;
/// Random translation with optional coverage scaling.
/// Draw offsets are scoped to one draw; the native layer is reset afterwards.
#[derive(Clone)]
pub struct SceneShake {
    stage: u8,
    amplitude: [f32; 2],
    kind: u8,
    duration: u32,
    first_tick_cap: Option<u32>,
    elapsed: u32,
    remaining_repeats: i32,
    active: bool,
    waiting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SceneShakeFrame {
    Transform { offset: [f32; 2], scale: [f32; 2] },
    RadialBlur { extent: f32 },
}

impl SceneShake {
    pub fn new(
        stage: u8,
        amplitude: [f32; 2],
        duration: u32,
        first_tick_cap: u32,
    ) -> Result<Self, ShakeValueError> {
        Self::with_repeats(stage, amplitude, duration, first_tick_cap, 0, 3)
    }

    fn with_repeats(
        stage: u8,
        amplitude: [f32; 2],
        duration: u32,
        first_tick_cap: u32,
        remaining_repeats: i32,
        kind: u8,
    ) -> Result<Self, ShakeValueError> {
        if amplitude.iter().any(|v| !(0.0..2147483648.0).contains(v)) {
            return Err(ShakeValueError);
        }
        Ok(Self {
            stage,
            amplitude,
            kind,
            duration: duration.max(1),
            first_tick_cap: Some(first_tick_cap),
            elapsed: 0,
            remaining_repeats,
            active: true,
            waiting: false,
        })
    }
    pub fn kind(&self) -> u8 {
        self.kind
    }
    pub fn stage(&self) -> u8 {
        self.stage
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
        if self.remaining_repeats != 0 {
            // 428830 wraps strictly past the endpoint. The entire update
            // wraps even if this delta exhausts the remaining repetitions.
            if self.elapsed > self.duration {
                let wraps = (self.elapsed - 1) / self.duration;
                self.elapsed -= wraps * self.duration;
                if self.remaining_repeats > 0 {
                    self.remaining_repeats -= wraps.min(self.remaining_repeats as u32) as i32;
                }
            }
            return false;
        }

        self.elapsed = self.elapsed.min(self.duration);
        self.active = self.elapsed < self.duration;
        !self.active
    }
    /// The adapter supplies its random source. Native uses CRT rand at draw time;
    /// deterministic test samples are not claims of matching a live random seed.
    pub fn draw_offset(&self, stage: u8, random: impl FnMut() -> u32) -> Option<[f32; 2]> {
        if self.kind == 2 {
            return None;
        }
        self.random_offset(stage, random).map(|offset| {
            if self.kind == 4 {
                offset.map(|v| v.min(0.0))
            } else {
                offset
            }
        })
    }

    pub fn uses_frame_effect(&self) -> bool {
        self.kind != 3
    }

    pub fn draw_frame(
        &self,
        stage: u8,
        extent: [u32; 2],
        random: impl FnMut() -> u32,
    ) -> Option<SceneShakeFrame> {
        if !self.active || stage != self.stage {
            return None;
        }
        if self.kind == 2 {
            let p = (f64::from(self.elapsed) / f64::from(self.duration)) as f32;
            let phase = (p * 2.0).min(2.0 - p * 2.0);
            let wave = ((f64::from(phase) * std::f64::consts::PI - std::f64::consts::FRAC_PI_2)
                .sin()
                + 1.0)
                * 0.5;
            let [min, max] = self.amplitude;
            let extent = min + (f64::from(max - min) * wave) as f32;
            return Some(SceneShakeFrame::RadialBlur { extent });
        }
        let offset = self.random_offset(stage, random)?;
        if self.kind == 4 {
            let [width, height] = extent.map(|v| v as f32);
            let [x, y] = offset;
            Some(SceneShakeFrame::Transform {
                offset: [x.min(0.0), y.min(0.0)],
                scale: [(width + x.abs()) / width, (height + y.abs()) / height],
            })
        } else {
            Some(SceneShakeFrame::Transform {
                offset,
                scale: [1.0; 2],
            })
        }
    }

    fn random_offset(&self, stage: u8, mut random: impl FnMut() -> u32) -> Option<[f32; 2]> {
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
        self.validate_callback_instruction()
            .map_err(ShakeError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
            || self.shake_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(ShakeError::Session);
        }
        let pc = self.control.pc;
        if self.callback_active_context()
            && self.scene_shake.as_ref().is_some_and(SceneShake::active)
            && self.location().opcode == Some(0x67)
        {
            return Err(ShakeError::Session(
                SessionError::UnsupportedCallbackContext { pc },
            ));
        }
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
        let zoom = p.kind == 4 && p.stage == 2 && p.repeats == 0;
        let radial_blur = p.kind == 2 && p.stage == 2 && p.repeats == -1 && p.wait_mode == 0;
        if settings.speed != 0
            || (p.kind != 3 && !zoom && !radial_blur)
            || (p.repeats < 0 && !radial_blur)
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
            i32::from(p.repeats),
            p.kind,
        )
        .map_err(|_| ShakeError::UnsupportedParameters { pc })?;
        shake.waiting = p.wait_mode == 2;
        self.scene_shake = Some(shake);
        if p.wait_mode == 2 {
            self.finish_callback_batch();
        }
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
    pub fn shake_wait_blocks_dispatch(&self) -> bool {
        !self.callback_batch && self.has_pending_shake_wait()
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

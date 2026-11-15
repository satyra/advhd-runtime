use crate::{
    AnimationCurve, NativeScriptVm, PositionAnimationError, SceneState, ScriptStepOutcome,
    SessionError, StandardGraphic, StepOutcome,
};
use advhd_script::native_animation::{AnimationParameters, AnimationWaitParameters};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
enum InputConsumer {
    Timer(usize),
    Pna(usize),
}

const CAMERA_EVENT_NAME: &[u16] = &[37, 67, 97, 109, 101, 114, 97, 37];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AnimationKey {
    layer: Vec<u16>,
    animation: Vec<u16>,
    context: i32,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct AnimationSession {
    pub(crate) waiting: Option<Vec<AnimationKey>>,
    same_batch_waits: Vec<AnimationKey>,
    events: VecDeque<AnimationKey>,
    input_registrations: VecDeque<(AnimationKey, Option<u64>)>,
    input_generation: u64,
}

impl AnimationSession {
    /// Native 521140 removes child wait registrations without stopping tracks
    /// or retracting completion events already queued by the frame update.
    pub(crate) fn cancel_wait_registrations(&mut self) {
        self.waiting = None;
        self.same_batch_waits.clear();
        self.input_registrations.clear();
    }

    pub(crate) fn cancel_layer_registrations(&mut self, selector: &[u16]) {
        if let Some(waits) = &mut self.waiting {
            waits.retain(|wait| wait.layer != selector);
            if waits.is_empty() {
                self.waiting = None;
            }
        }
        self.same_batch_waits.retain(|wait| wait.layer != selector);
        self.input_registrations
            .retain(|(key, _)| key.layer != selector);
    }
}

#[derive(Debug)]
pub enum AnimationError<E> {
    Session(SessionError),
    Host(E),
    NotAnimation {
        pc: usize,
    },
    UnsupportedParameters {
        pc: usize,
    },
    UnsupportedInputContext {
        pc: usize,
        context: &'static str,
    },
    UnsupportedInput {
        pc: usize,
        registrations: Vec<(Vec<u16>, Vec<u16>, i32)>,
    },
    UnsupportedDuration {
        pc: usize,
        bits: u32,
    },
    Bank {
        pc: usize,
        error: PositionAnimationError,
    },
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Scene transform group 2 and its verified immediate or blocking start.
    pub fn step_camera_animation<P, S, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        mut resolve_name: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
    ) -> Result<ScriptStepOutcome, AnimationError<E>> {
        self.validate_callback_instruction()
            .map_err(AnimationError::Session)?;
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        let pc = self.control.pc;
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(pc)
            .map_err(|error| AnimationError::Session(SessionError::Control(error)))?];
        let unsupported = || AnimationError::UnsupportedParameters { pc };
        match instruction.opcode {
            0x97 => {
                let args = instruction.operands;
                if args[..3] != [2, 0, 0] {
                    return Err(unsupported());
                }
                let mut values = args[3..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| f32::from_le_bytes(*bytes));
                let scale = [
                    values.next().unwrap(),
                    values.next().unwrap(),
                    values.next().unwrap(),
                ];
                if !scale[..2]
                    .iter()
                    .all(|value| value.is_finite() && *value > 0.0)
                    || !scale[2].is_finite()
                    || values.next().unwrap() != 0.0
                {
                    return Err(unsupported());
                }
                scene.camera_vectors[2] = scale;
            }
            0x98 => {
                let p = AnimationParameters::parse_scene(instruction.operands)
                    .expect("validated 98 layout");
                if p.group != 2
                    || p.curve != 2
                    || p.indirect_mask != 0
                    || p.repeat != 0
                    || p.delay_seconds != 0.0
                    || p.values[2..] != [0.0; 2]
                    || !p.values[..2]
                        .iter()
                        .all(|value| value.is_finite() && *value >= 0.0)
                {
                    return Err(unsupported());
                }
                let duration = p.duration_seconds * 1000.0;
                if !(1.0..2147483648.0).contains(&duration) {
                    return Err(AnimationError::UnsupportedDuration {
                        pc,
                        bits: duration.to_bits(),
                    });
                }
                let name = resolve_name(p.animation_name).map_err(AnimationError::Host)?;
                scene
                    .camera_animations
                    .register_channels(
                        name,
                        3,
                        &p.values[..2],
                        AnimationCurve::try_from(p.curve).unwrap(),
                        duration as u32,
                        0,
                    )
                    .map_err(|error| AnimationError::Bank { pc, error })?;
            }
            0x99 => {
                let p = AnimationWaitParameters::parse_scene(instruction.operands)
                    .expect("validated 99 layout");
                if p.repeat_override != 0
                    || !matches!(p.wait_mode, 0 | 2)
                    || p.flag != 0
                    || !p.callback.is_empty()
                {
                    return Err(unsupported());
                }
                let name = resolve_name(p.animation_name).map_err(AnimationError::Host)?;
                scene
                    .camera_animations
                    .start(&name, 0)
                    .map_err(|error| AnimationError::Bank { pc, error })?;
                if p.wait_mode == 0 {
                    self.control.pc = instruction.next_pc;
                    return Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                        from: pc,
                        to: instruction.next_pc,
                        opcode: 0x99,
                    }));
                }
                self.register_animation_wait(AnimationKey {
                    layer: CAMERA_EVENT_NAME.to_vec(),
                    animation: name,
                    context: -1,
                });
                self.end_animation_dispatch_batch();
                self.control.pc = instruction.next_pc;
                return Ok(ScriptStepOutcome::AnimationDispatched {
                    from: pc,
                    to: instruction.next_pc,
                    batch_end: true,
                });
            }
            _ => return Err(AnimationError::NotAnimation { pc }),
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: instruction.opcode,
        }))
    }

    /// Groups 0..3, independent alpha, position/scale XY and rotation tracks
    /// under one name. Empty callback mode 0/2/3, flag zero, finite replays only.
    /// Mode 3 registers a wait without ending this dispatch batch. The host
    /// must call `end_animation_dispatch_batch` on other batch boundaries.
    /// prepare_wait represents the verified resource preparation boundary;
    /// a no-op closure is not a production implementation of native prefetch.
    pub fn step_animation<P, S, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        mut resolve_name: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        mut prepare_wait: impl FnMut() -> Result<(), E>,
    ) -> Result<ScriptStepOutcome, AnimationError<E>> {
        self.validate_callback_instruction()
            .map_err(AnimationError::Session)?;
        if let Some(wait) = self.pending_dispatch_wait() {
            return Ok(wait);
        }
        let from = self.control.pc;
        let opcode = self.location().opcode;
        if !matches!(opcode, Some(0x47 | 0x48 | 0x57 | 0x58)) {
            return Err(AnimationError::NotAnimation { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| AnimationError::Session(SessionError::Control(e)))?];
        if opcode == Some(0x58) {
            let end = instruction.operands.iter().position(|&b| b == 0).unwrap();
            let layer = resolve_name(&instruction.operands[..end]).map_err(AnimationError::Host)?;
            let animation =
                resolve_name(&instruction.operands[end + 1..instruction.operands.len() - 1])
                    .map_err(AnimationError::Host)?;
            if let Some(graphic) = scene.layers.get_mut(&layer) {
                self.animations
                    .same_batch_waits
                    .retain(|key| key.layer != layer || key.animation != animation);
                self.animations
                    .input_registrations
                    .retain(|(key, _)| key.layer != layer || key.animation != animation);
                if let Some(waits) = &mut self.animations.waiting {
                    waits.retain(|key| key.layer != layer || key.animation != animation);
                    if waits.is_empty() {
                        self.animations.waiting = None;
                    }
                }
                graphic.payload.animations.remove(&animation);
            }
        } else if opcode == Some(0x57) {
            let end = instruction.operands.iter().position(|&b| b == 0).unwrap();
            let name = resolve_name(&instruction.operands[..end]).map_err(AnimationError::Host)?;
            let limit = i16::from_le_bytes(instruction.operands[end + 1..].try_into().unwrap());
            if let Some(layer) = scene.layers.get_mut(&name) {
                layer
                    .payload
                    .animations
                    .set_history_limit(limit)
                    .map_err(|error| AnimationError::Bank { pc: from, error })?;
            }
        } else if opcode == Some(0x47) {
            let p = AnimationParameters::parse(instruction.operands).expect("validated 47 layout");
            let curve = AnimationCurve::try_from(p.curve)
                .map_err(|_| AnimationError::UnsupportedParameters { pc: from })?;
            if !matches!(p.group, 0..=3 | 10) || !matches!(p.repeat, -1 | 0) {
                return Err(AnimationError::UnsupportedParameters { pc: from });
            }
            let mut values = [
                p.values[0],
                p.values[1],
                p.values[2],
                p.values[3],
                p.duration_seconds,
                p.delay_seconds,
            ];
            for (i, value) in values.iter_mut().enumerate() {
                if p.indirect_mask & (0x80 >> i) != 0 {
                    *value = self
                        .control
                        .indirect_number(*value)
                        .map_err(|e| AnimationError::Session(SessionError::Control(e)))?;
                }
            }
            let mut ticks = [0; 2];
            for (out, value) in ticks.iter_mut().zip(&values[4..]) {
                let value = value * 1000.0;
                if !(0.0..2147483648.0).contains(&value) {
                    return Err(AnimationError::UnsupportedDuration {
                        pc: from,
                        bits: value.to_bits(),
                    });
                }
                *out = value as u32;
            }
            if p.repeat == -1 && (p.group != 1 || p.curve != 0 || ticks[0] == 0 || ticks[1] != 0) {
                return Err(AnimationError::UnsupportedParameters { pc: from });
            }
            let layer = resolve_name(p.layer_name).map_err(AnimationError::Host)?;
            let animation = resolve_name(p.animation_name).map_err(AnimationError::Host)?;
            if let Some(layer) = scene.layers.get_mut(&layer) {
                let rotation = [values[2], values[1], values[0]];
                let (channel, displacements) = match p.group {
                    0 => (0, &values[3..4]),
                    1 => (1, &values[..2]),
                    2 => (3, &values[..2]),
                    3 => (5, &rotation[..]),
                    10 => (22, &values[..2]),
                    _ => unreachable!(),
                };
                let bank = &mut layer.payload.animations;
                let registration = if p.repeat == -1 {
                    bank.register_looping_position(animation, displacements, ticks[0])
                } else {
                    bank.register_channels(
                        animation,
                        channel,
                        displacements,
                        curve,
                        ticks[0],
                        ticks[1],
                    )
                };
                registration.map_err(|error| AnimationError::Bank { pc: from, error })?;
            }
        } else {
            let p =
                AnimationWaitParameters::parse(instruction.operands).expect("validated 48 layout");
            if (self.callback_active_context() && !matches!(p.wait_mode, 2 | 3))
                || p.flag != 0
                || !p.callback.is_empty()
                || !matches!(p.wait_mode, 0 | 2 | 3)
                || p.repeat_override < -1
                || (p.repeat_override == -1 && !matches!(p.wait_mode, 0 | 2))
            {
                return Err(AnimationError::UnsupportedParameters { pc: from });
            }
            let layer_name = resolve_name(p.layer_name).map_err(AnimationError::Host)?;
            let animation = resolve_name(p.animation_name).map_err(AnimationError::Host)?;
            if let Some(layer) = scene.layers.get_mut(&layer_name) {
                if layer.payload.animations.is_looping(&animation)
                    && (!matches!(p.wait_mode, 0 | 2) || p.repeat_override != 0)
                {
                    return Err(AnimationError::UnsupportedParameters { pc: from });
                }
                layer
                    .payload
                    .animations
                    .check_start_with_replays(&animation, i32::from(p.repeat_override))
                    .map_err(|error| AnimationError::Bank { pc: from, error })?;
                if p.wait_mode != 0 {
                    prepare_wait().map_err(AnimationError::Host)?;
                }
                layer
                    .payload
                    .animations
                    .start_with_override(&animation, i32::from(p.repeat_override))
                    .map_err(|error| AnimationError::Bank { pc: from, error })?;
                if p.wait_mode != 0 {
                    self.register_animation_wait(AnimationKey {
                        layer: layer_name,
                        animation,
                        context: -1,
                    });
                    let batch_end = p.wait_mode == 2;
                    if batch_end {
                        self.end_animation_dispatch_batch();
                        self.finish_callback_batch();
                    }
                    self.control.pc = instruction.next_pc;
                    return Ok(ScriptStepOutcome::AnimationDispatched {
                        from,
                        to: instruction.next_pc,
                        batch_end,
                    });
                }
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: opcode.unwrap(),
        }))
    }

    fn register_animation_wait(&mut self, key: AnimationKey) {
        self.animations
            .input_registrations
            .push_back((key.clone(), Some(self.next_input_order)));
        self.next_input_order += 1;
        self.animations.same_batch_waits.push(key);
    }

    /// A semantic input revision for hosts which must retain replay decisions
    /// after an animation was selected through either pure or text input.
    pub fn animation_input_generation(&self) -> u64 {
        self.animations.input_generation
    }

    /// Stable native registration identity for a gesture without a text page.
    /// A selected registration is reinserted with input_accept=0 and has no token.
    pub fn pending_animation_input(&self) -> Option<u64> {
        if self.pending_text.is_some() || self.parallel_active() {
            return None;
        }
        self.pending_wait_input()
    }

    fn pending_wait_input(&self) -> Option<u64> {
        let animation = self
            .animations
            .input_registrations
            .iter()
            .filter_map(|(_, order)| *order)
            .min();
        match (animation, self.first_input_consumer()) {
            (Some(order), Some((_, timer_order, token))) if timer_order <= order => Some(token),
            (Some(order), _) => Some(order),
            (None, Some((_, _, token))) => Some(token),
            (None, None) => None,
        }
    }

    fn first_input_consumer(&self) -> Option<(InputConsumer, u64, u64)> {
        let timer = self
            .first_input_timer()
            .map(|(index, order, token)| (InputConsumer::Timer(index), order, token));
        let pna = self
            .first_input_pna()
            .map(|(index, order, token)| (InputConsumer::Pna(index), order, token));
        match (timer, pna) {
            (Some(timer), Some(pna)) => Some(if timer.1 <= pna.1 { timer } else { pna }),
            (timer, pna) => timer.or(pna),
        }
    }

    fn consume_wait_input(&mut self, consumer: InputConsumer) {
        match consumer {
            InputConsumer::Timer(index) => self.consume_input_timer(index),
            InputConsumer::Pna(index) => self.consume_input_pna(index),
        }
    }

    /// Deliver a pure-animation gesture without manufacturing a TextWait.
    /// Stale UI tokens do nothing; actual selection leaves the wait pending until
    /// a later animation frame produces and consumes the native completion event.
    pub fn interrupt_animation_waits<P, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        id: u64,
    ) -> Result<bool, AnimationError<()>> {
        if self.pending_wait_input() != Some(id) {
            return Ok(false);
        }
        let timer = self.first_input_consumer();
        let selected: Vec<_> = self
            .animations
            .input_registrations
            .iter()
            .filter(|(_, order)| {
                order.is_some_and(|order| {
                    timer.is_none_or(|(_, timer_order, _)| order < timer_order)
                })
            })
            .map(|(key, _)| key.clone())
            .collect();
        // Native type-2 selection removes only its timer. The separately
        // verified property selections also leave their nonblocking transition alive.
        let async_timer_only =
            matches!(timer, Some((InputConsumer::Timer(_), _, _))) && selected.is_empty();
        let unsupported_context = if self.pending_text.is_some() {
            Some("text")
        } else if self.parallel_active() {
            Some("parallel")
        } else if !self.timers.input_enabled && self.timers.has_input_wait() {
            Some("input timer")
        } else if !self.pna_session.input_enabled && self.pna_session.has_input_wait() {
            Some("input PNA")
        } else if self.pending_window.is_some() {
            Some("message window")
        } else if self.pending_capture.is_some() {
            Some("scene capture")
        } else if self.transition.waiting
            || (self.transition_active()
                && !async_timer_only
                && !self.can_interrupt_verified_transition_animation(scene, &selected)
                && !self.can_interrupt_dual_position_fade(scene, &selected))
        {
            Some("transition")
        } else if self.has_pending_shake_wait()
            || self
                .scene_shake
                .as_ref()
                .is_some_and(crate::SceneShake::active)
        {
            Some("scene shake")
        } else {
            None
        };
        if let Some(context) = unsupported_context {
            return Err(AnimationError::UnsupportedInputContext {
                pc: self.control.pc,
                context,
            });
        }
        self.check_animation_input(scene, &selected)?;
        let changed_animation = !selected.is_empty();
        self.apply_animation_input(scene, selected);
        if let Some((consumer, _, _)) = timer {
            self.consume_wait_input(consumer);
            if !changed_animation {
                self.animations.input_generation += 1;
            }
        }
        Ok(true)
    }

    fn can_interrupt_verified_transition_animation<P, S>(
        &self,
        scene: &SceneState<StandardGraphic<P>, S>,
        selected: &[AnimationKey],
    ) -> bool {
        let [key] = selected else { return false };
        if !(self.async_additive_flash_running() || self.async_short_crop_running())
            || self.callback_active_context()
            || self.has_pending_timer_wait()
            || self.has_pending_pna_wait()
            || self.animations.waiting.as_deref() != Some(selected)
        {
            return false;
        }
        let program = self.control.program;
        let Ok(index) = program.index(self.control.pc) else {
            return false;
        };
        let Some([.., start, next]) = program.instructions.get(..=index) else {
            return false;
        };
        if (start.opcode, next.opcode) != (0x48, 0x57) {
            return false;
        }
        let start = AnimationWaitParameters::parse(start.operands).expect("validated 48 layout");
        // Verified IYO and opening sequences both continue with the same
        // layer's zero history limit. Other 48/57 combinations remain unverified.
        if next.operands.strip_suffix(&[0, 0, 0]) != Some(start.layer_name) {
            return false;
        }
        (
            start.repeat_override,
            start.wait_mode,
            start.flag,
            start.callback,
        ) == (0, 2, 0, &[])
            && scene.layers.get(&key.layer).is_some_and(|layer| {
                layer.payload.kind == crate::GraphicKind::Standard
                    && ((self.async_additive_flash_running()
                        && layer
                            .payload
                            .animations
                            .is_running_iyo_scale(&key.animation))
                        || (self.async_short_crop_running()
                            && layer
                                .payload
                                .animations
                                .is_running_short_position(&key.animation)))
            })
    }

    fn can_interrupt_dual_position_fade<P, S>(
        &self,
        scene: &SceneState<StandardGraphic<P>, S>,
        selected: &[AnimationKey],
    ) -> bool {
        if !self.async_dual_position_fade_running()
            || selected.len() != 2
            || selected[0].layer == selected[1].layer
            || self.callback_active_context()
            || self.has_pending_timer_wait()
            || self.has_pending_pna_wait()
            || self.animations.waiting.as_deref() != Some(selected)
        {
            return false;
        }
        let program = self.control.program;
        let Ok(index) = program.index(self.control.pc) else {
            return false;
        };
        if program
            .instructions
            .get(index)
            .is_none_or(|instruction| instruction.opcode != 0x57)
        {
            return false;
        }
        // 45/09 update transforms/variables between these animation commands.
        // Keep the actual mode3 then mode2 registrations and both history limits.
        let mut commands = Vec::new();
        for instruction in program.instructions[..=index].iter().rev() {
            match instruction.opcode {
                0x47 | 0x48 | 0x57 => commands.push(instruction),
                0x45 | 0x09 => {}
                _ => return false,
            }
            if commands.len() == 6 {
                break;
            }
        }
        if commands.len() != 6 {
            return false;
        }
        for ((key, commands), expected_mode) in selected
            .iter()
            .rev()
            .zip(commands.as_chunks::<3>().0)
            .zip([2, 3])
        {
            let [next, start, create] = commands;
            if (next.opcode, start.opcode, create.opcode) != (0x57, 0x48, 0x47) {
                return false;
            }
            let start =
                AnimationWaitParameters::parse(start.operands).expect("validated 48 layout");
            let create = AnimationParameters::parse(create.operands).expect("validated 47 layout");
            if (
                start.repeat_override,
                start.wait_mode,
                start.flag,
                start.callback,
            ) != (0, expected_mode, 0, &[])
                || (create.layer_name, create.animation_name)
                    != (start.layer_name, start.animation_name)
                || (
                    create.group,
                    create.curve,
                    create.duration_seconds,
                    create.repeat,
                    create.delay_seconds,
                ) != (1, 2, 0.7, 0, 0.0)
                || !matches!(create.indirect_mask, 0 | 0xc0)
                || create.values
                    != if create.indirect_mask == 0 {
                        [0.0, 30.0, 0.0, 0.0]
                    } else {
                        [5.0, 6.0, 0.0, 0.0]
                    }
                || next.operands.strip_suffix(&[0, 0, 0]) != Some(start.layer_name)
                || start
                    .layer_name
                    .iter()
                    .copied()
                    .map(u16::from)
                    .ne(key.layer.iter().copied())
                || start
                    .animation_name
                    .iter()
                    .copied()
                    .map(u16::from)
                    .ne(key.animation.iter().copied())
                || !scene.layers.get(&key.layer).is_some_and(|layer| {
                    (layer.payload.kind == crate::GraphicKind::Standard
                        // Original 4D2D90 constructs the same +11C property
                        // manager. Only its static parent (context -1) was
                        // verified; animated PNA frames remain outside scope.
                        || (expected_mode == 2 && layer.payload.kind == crate::GraphicKind::Pna
                            && key.context == -1
                            && layer.payload.pna.as_ref().is_some_and(|bank| !bank.is_running())))
                        && layer
                            .payload
                            .animations
                            .is_running_dual_fade_position(&key.animation)
                })
            {
                return false;
            }
        }
        true
    }

    fn check_animation_input<P, S, E>(
        &self,
        scene: &SceneState<StandardGraphic<P>, S>,
        selected: &[AnimationKey],
    ) -> Result<(), AnimationError<E>> {
        let pc = self.control.pc;
        if selected
            .iter()
            .enumerate()
            .any(|(index, key)| selected[..index].iter().any(|earlier| earlier == key))
            || selected.iter().any(|key| {
                key.context != -1
                    || key.layer == CAMERA_EVENT_NAME
                    || !scene
                        .layers
                        .get(&key.layer)
                        .is_some_and(|layer| layer.payload.animations.contains(&key.animation))
            })
        {
            return Err(AnimationError::UnsupportedInput {
                pc,
                registrations: selected
                    .iter()
                    .map(|key| (key.layer.clone(), key.animation.clone(), key.context))
                    .collect(),
            });
        }
        for key in selected {
            scene.layers[&key.layer]
                .payload
                .animations
                .check_interrupt(&key.animation)
                .map_err(|error| AnimationError::Bank { pc, error })?;
        }
        Ok(())
    }

    fn apply_animation_input<P, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        selected: Vec<AnimationKey>,
    ) {
        self.end_animation_dispatch_batch();
        if !selected.is_empty() {
            self.animations.input_generation += 1;
        }
        for key in selected {
            scene
                .layers
                .get_mut(&key.layer)
                .unwrap()
                .payload
                .animations
                .interrupt(&key.animation);
            let index = self
                .animations
                .input_registrations
                .iter()
                .position(|(candidate, order)| candidate == &key && order.is_some())
                .unwrap();
            self.animations.input_registrations.remove(index);
            self.animations
                .input_registrations
                .push_back((key.clone(), None));
            let waits = self.animations.waiting.as_mut().unwrap();
            let index = waits.iter().position(|wait| wait == &key).unwrap();
            waits.remove(index);
            waits.push(key);
        }
    }

    /// Whether this valid text gesture would also select a native non-text
    /// wait. Ordinary PC replay must let those waits finish naturally instead.
    /// Parallel text uses its existing independent root-input path.
    pub fn text_input_changes_waits(&self, displayed: crate::TextWait) -> bool {
        if self.parallel_active() || self.pending_text != Some(displayed) {
            return false;
        }
        let (cutoff, timer) = self.text_input_cutoff(displayed);
        timer.is_some()
            || self
                .animations
                .input_registrations
                .iter()
                .any(|(_, order)| order.is_some_and(|order| order < cutoff))
    }

    fn text_input_cutoff(&self, displayed: crate::TextWait) -> (u64, Option<InputConsumer>) {
        let text_id = self.callback_text_waits.front().unwrap_or(&displayed).id;
        let text_order = self
            .text_input_order
            .get(&text_id)
            .copied()
            .expect("displayed text has a native input registration order");
        let timer = self
            .first_input_consumer()
            .filter(|(_, timer_order, _)| *timer_order <= text_order);
        (
            timer.map_or(text_order, |(_, order, _)| order),
            timer.map(|(index, _, _)| index),
        )
    }

    /// Deliver one fully displayed page gesture through native registration order.
    /// One selected animation wait finishes on the next animation frame; the forwarded
    /// empty type-0 event then consumes the first text registration in this call.
    /// The host page cleanup is the same boundary as ordinary text input.
    pub fn advance_text_with_animations<P, S, H: crate::TextAdvanceHost>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        displayed: crate::TextWait,
        host: &mut H,
    ) -> Result<crate::TextAdvance, AnimationError<H::Error>> {
        if self.parallel_active() {
            return self
                .advance_parallel_root_text(displayed, host)
                .map_err(AnimationError::Host);
        }
        if self.pending_text != Some(displayed) {
            return Ok(crate::TextAdvance::Ignored);
        }
        let (cutoff, timer) = self.text_input_cutoff(displayed);
        let selected: Vec<_> = self
            .animations
            .input_registrations
            .iter()
            .filter(|(_, order)| order.is_some_and(|order| order < cutoff))
            .map(|(key, _)| key.clone())
            .collect();
        self.check_animation_input(scene, &selected)?;
        if let Some(consumer) = timer {
            if !self.pna_session.input_enabled && self.pna_session.has_input_wait() {
                return Err(AnimationError::UnsupportedInputContext {
                    pc: self.control.pc,
                    context: "input PNA",
                });
            }
            let changed_animation = !selected.is_empty();
            self.apply_animation_input(scene, selected);
            self.consume_wait_input(consumer);
            if !changed_animation {
                self.animations.input_generation += 1;
            }
            return Ok(self.retain_text_after_nontext_input(displayed));
        }
        // Host errors leave VM/controller state intact.
        let result = self
            .advance_text(displayed, host)
            .map_err(AnimationError::Host)?;
        self.apply_animation_input(scene, selected);
        Ok(result)
    }

    /// Seal waits registered by mode 3. Call whenever the host ends a script
    /// dispatch batch, before attempting the next batch. Mode 2 seals its own
    /// batch; repeated calls without new registrations have no effect.
    pub fn end_animation_dispatch_batch(&mut self) {
        if !self.animations.same_batch_waits.is_empty() {
            self.animations
                .waiting
                .get_or_insert_with(Vec::new)
                .append(&mut self.animations.same_batch_waits);
        }
    }

    /// Whether the current batch boundary is blocked by animation waits.
    pub fn has_pending_animation_wait(&self) -> bool {
        self.animations.waiting.is_some()
    }

    /// Ready callbacks bypass existing registrations for their first batch.
    pub fn animation_wait_blocks_dispatch(&self) -> bool {
        !self.callback_batch && self.has_pending_animation_wait()
    }

    /// Normal-speed frame update. Caller supplies the native event context;
    /// normal 48 registrations match -1. Updating never releases script waits.
    pub fn advance_animations<P, S>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, S>,
        delta: u32,
        first_tick_cap: u32,
        context: i32,
    ) -> usize {
        let mut count = 0;
        for animation in scene.camera_animations.advance_layer(
            &mut scene.camera_vectors,
            &mut 1.0,
            &mut [0.0; 2],
            delta,
            first_tick_cap,
        ) {
            self.animations.events.push_back(AnimationKey {
                layer: CAMERA_EVENT_NAME.to_vec(),
                animation,
                context,
            });
            count += 1;
        }
        for name in &scene.order {
            let graphic = &mut scene.layers.get_mut(name).unwrap().payload;
            for animation in graphic.animations.advance_layer(
                &mut graphic.vectors,
                &mut graphic.color[3],
                &mut graphic.secondary_mask_offset,
                delta,
                first_tick_cap,
            ) {
                self.animations.events.push_back(AnimationKey {
                    layer: name.clone(),
                    animation,
                    context,
                });
                count += 1;
            }
        }
        count
    }

    /// Host handles the normal type-5 auxiliary-object cleanup (engine+1AB8).
    /// An empty-table fixture may explicitly do nothing; production must resolve
    /// this boundary. A failed callback keeps the event queued and wait intact.
    pub fn consume_animation_events<E>(
        &mut self,
        mut finish_event: impl FnMut(&[u16], &[u16], i32) -> Result<(), E>,
    ) -> Result<usize, E> {
        let mut count = 0;
        while let Some(event) = self.animations.events.front() {
            finish_event(&event.layer, &event.animation, event.context)?;
            let registered = self.animations.waiting.as_mut().and_then(|waits| {
                waits.iter().position(|key| key == event).map(|index| {
                    waits.remove(index);
                    waits.is_empty()
                })
            });
            if registered == Some(true) {
                self.animations.waiting = None;
            }
            if registered.is_none() {
                if let Some(index) = self
                    .animations
                    .same_batch_waits
                    .iter()
                    .position(|key| key == event)
                {
                    self.animations.same_batch_waits.remove(index);
                }
            }
            if let Some(index) = self
                .animations
                .input_registrations
                .iter()
                .position(|(key, _)| key == event)
            {
                self.animations.input_registrations.remove(index);
            }
            self.animations.events.pop_front();
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeControlVm, NativeProgram};
    fn input_scene() -> SceneState<StandardGraphic<()>, ()> {
        let mut animations = crate::PositionAnimationBank::default();
        animations
            .register_channels(vec![2], 1, &[100.0, 20.0], AnimationCurve::Linear, 1000, 0)
            .unwrap();
        animations.start(&[2], 0).unwrap();
        let graphic = StandardGraphic {
            kind: crate::GraphicKind::Standard,
            pna: None,
            identity: crate::GraphicIdentity {
                archive: vec![],
                resource: vec![],
            },
            enabled: true,
            option: 0,
            association_mode: 0,
            vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
            color: [1.0; 4],
            source_rect: None,
            effects: vec![],
            payload: (),
            secondary_mask: None,
            secondary_mask_offset: [0.0; 2],
            animations,
        };
        let mut scene = SceneState::default();
        assert!(scene
            .insert_layer(
                vec![1],
                crate::SceneLayer {
                    associated_name: vec![],
                    payload: graphic
                }
            )
            .is_ok());
        scene
    }

    #[derive(Default)]
    struct PageHost(usize);
    impl crate::TextAdvanceHost for PageHost {
        type Error = ();
        fn finish_unvoiced_page(&mut self) -> Result<(), ()> {
            self.0 += 1;
            Ok(())
        }
    }

    #[test]
    fn durable_snapshot_preserves_active_scene_tracks_and_wait_events() {
        let program = NativeProgram::decode(&[], 1)
            .unwrap()
            .with_origin("ANIMATION".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        };
        vm.register_animation_wait(key);
        vm.end_animation_dispatch_batch();
        let mut scene = input_scene();
        vm.advance_animations(&mut scene, 16, 16, -1);
        vm.advance_animations(&mut scene, 184, 16, -1);
        let encoded = bincode::serialize(&crate::VmSnapshot::capture(&vm).unwrap()).unwrap();
        let snapshot: crate::VmSnapshot = bincode::deserialize(&encoded).unwrap();
        let mut restored = snapshot.restore(|_| Some(&program)).unwrap();
        let scene_bytes = bincode::serialize(&scene).unwrap();
        let mut restored_scene: SceneState<StandardGraphic<()>, ()> =
            bincode::deserialize(&scene_bytes).unwrap();
        assert_eq!(
            restored.pending_animation_input(),
            vm.pending_animation_input()
        );
        for delta in [16, 200, 900] {
            assert_eq!(
                vm.advance_animations(&mut scene, delta, 16, -1),
                restored.advance_animations(&mut restored_scene, delta, 16, -1)
            );
            assert_eq!(
                bincode::serialize(&scene).unwrap(),
                bincode::serialize(&restored_scene).unwrap()
            );
            // Include the completion queue before consumers remove it.
            assert_eq!(
                bincode::serialize(&crate::VmSnapshot::capture(&vm).unwrap()).unwrap(),
                bincode::serialize(&crate::VmSnapshot::capture(&restored).unwrap()).unwrap()
            );
            assert_eq!(
                vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap(),
                restored
                    .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap()
            );
        }
        assert!(!restored.has_pending_animation_wait());
    }

    #[test]
    fn pure_animation_tokens_preserve_waits_and_cloned_input_eligibility() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        };
        vm.register_animation_wait(key.clone());
        vm.end_animation_dispatch_batch();
        let mut scene = input_scene();
        vm.advance_animations(&mut scene, 16, 16, -1);
        vm.advance_animations(&mut scene, 184, 16, -1);
        let id = vm.pending_animation_input().unwrap();
        let mut before_vm = vm.clone();
        let mut before_scene = scene.clone();
        assert!(!vm.interrupt_animation_waits(&mut scene, id + 1).unwrap());
        assert_eq!(vm.pending_animation_input(), Some(id));
        assert!(vm.interrupt_animation_waits(&mut scene, id).unwrap());
        assert_eq!(vm.pending_animation_input(), None);
        assert!(vm.has_pending_animation_wait());
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [20.0, 4.0, 0.0]);
        let mut after_vm = vm.clone();
        let mut after_scene = scene.clone();
        for (timeline, scene) in [(&mut vm, &mut scene), (&mut after_vm, &mut after_scene)] {
            assert!(!timeline.interrupt_animation_waits(scene, id).unwrap());
            assert_eq!(timeline.advance_animations(scene, 16, 16, -1), 1);
            assert_eq!(
                scene.layers[&vec![1]].payload.vectors[0],
                [100.0, 20.0, 0.0]
            );
            assert!(timeline.has_pending_animation_wait());
            timeline
                .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                .unwrap();
            assert!(!timeline.has_pending_animation_wait());
        }
        assert_eq!(before_vm.pending_animation_input(), Some(id));
        before_vm.advance_animations(&mut before_scene, 16, 16, -1);
        assert_eq!(
            before_scene.layers[&vec![1]].payload.vectors[0],
            [21.6, 4.32, 0.0]
        );
        assert!(before_vm
            .interrupt_animation_waits(&mut before_scene, id)
            .unwrap());
        // A later registration has a fresh identity; queued input cannot affect it.
        vm.register_animation_wait(key);
        vm.end_animation_dispatch_batch();
        assert_eq!(vm.pending_animation_input(), Some(id + 1));
        assert!(!vm.interrupt_animation_waits(&mut before_scene, id).unwrap());
        assert_eq!(vm.pending_animation_input(), Some(id + 1));
    }

    #[test]
    fn pure_animation_input_rejects_text_and_multiple_registrations_atomically() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut scene = input_scene();
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        vm.pending_text = Some(crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        });
        assert_eq!(vm.pending_animation_input(), None);
        assert!(matches!(
            vm.interrupt_animation_waits(&mut scene, 0),
            Err(AnimationError::UnsupportedInputContext {
                context: "text",
                ..
            })
        ));
        vm.pending_text = None;
        vm.register_animation_wait(AnimationKey {
            layer: vec![3],
            animation: vec![2],
            context: -1,
        });
        assert!(matches!(
            vm.interrupt_animation_waits(&mut scene, 0),
            Err(AnimationError::UnsupportedInput { .. })
        ));
        assert_eq!(vm.pending_animation_input(), Some(0));
        vm.advance_animations(&mut scene, 16, 16, -1);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [1.6, 0.32, 0.0]);
    }

    #[test]
    fn pure_animation_mixed_context_guard_preserves_input_and_clock() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for context in [
            "input timer",
            "message window",
            "scene capture",
            "transition",
            "scene shake",
        ] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut scene = input_scene();
            vm.register_animation_wait(AnimationKey {
                layer: vec![1],
                animation: vec![2],
                context: -1,
            });
            vm.end_animation_dispatch_batch();
            match context {
                "input timer" => vm
                    .timers
                    .waiting
                    .push_back(crate::timer_session::TimerWait {
                        name: vec![3],
                        accepts_input: true,
                        input_order: 0,
                        input_token: 1u64 << 62,
                    }),
                "message window" => {
                    vm.begin_message_window(1, 0, 0).unwrap();
                }
                "scene capture" => {
                    vm.begin_scene_capture(0, 0).unwrap();
                }
                "transition" => vm.transition.waiting = true,
                "scene shake" => {
                    vm.scene_shake = Some(crate::SceneShake::new(0, [2.0; 2], 1000, 16).unwrap())
                }
                _ => unreachable!(),
            }
            let saved = vm.clone();
            assert_eq!(vm.pending_animation_input(), Some(0));
            assert!(!vm.interrupt_animation_waits(&mut scene, 999).unwrap());
            assert!(matches!(vm.interrupt_animation_waits(&mut scene, 0),
                Err(AnimationError::UnsupportedInputContext { pc: 0, context: actual }) if actual == context));
            assert_eq!(vm.pending_animation_input(), Some(0));
            assert_eq!(vm.animations.waiting, saved.animations.waiting);
            assert_eq!(
                vm.animations.input_registrations,
                saved.animations.input_registrations
            );
            assert_eq!(vm.pending_message_window(), saved.pending_message_window());
            assert_eq!(vm.pending_scene_capture(), saved.pending_scene_capture());
            assert_eq!(vm.timers.waiting, saved.timers.waiting);
            assert_eq!(vm.transition.waiting, saved.transition.waiting);
            assert_eq!(vm.scene_shake().is_some(), saved.scene_shake().is_some());
            assert_eq!(vm.location().pc, saved.location().pc);
            assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
            assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [1.6, 0.32, 0.0]);
        }
    }

    #[test]
    fn pure_animation_input_pna_guard_preserves_registration_and_playback() {
        struct Host;
        impl crate::GraphicsHost for Host {
            type Payload = ();
            type Error = ();
            fn decode_layer_name(&mut self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
                Ok(bytes.iter().map(|&value| u16::from(value)).collect())
            }
            fn resolve(&mut self, _: &[u16], _: &[u16]) -> Result<crate::ResolvedGraphic, ()> {
                unreachable!()
            }
            fn create_standard(
                &mut self,
                _: &crate::GraphicIdentity,
                _: bool,
                _: u8,
            ) -> Result<(), ()> {
                unreachable!()
            }
            fn has_mos(&mut self, _: &crate::GraphicIdentity) -> Result<bool, ()> {
                unreachable!()
            }
            fn notify_mos(&mut self, _: bool) {
                unreachable!()
            }
        }
        impl crate::PnaAnimationHost for Host {
            fn prepare_pna_frames(&mut self, _: &mut (), _: &[i16], _: bool) -> Result<u32, ()> {
                Ok(0)
            }
        }
        let mut bytes = vec![0x52, 1, 0, 3, 0];
        bytes.extend(1.0f32.to_le_bytes());
        bytes.extend([0; 6]);
        bytes.extend([2, 0]);
        let program = NativeProgram::decode(&bytes, 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut scene = input_scene();
        let graphic = &mut scene.layers.get_mut(&vec![1]).unwrap().payload;
        graphic.kind = crate::GraphicKind::Pna;
        let mut pna = crate::PnaAnimationBank::default();
        for (frame, fraction) in [(0, 0.0), (1, 0.5)] {
            pna.register(
                vec![3],
                crate::PnaKey {
                    frame,
                    fraction,
                    flag: false,
                },
            )
            .unwrap();
        }
        graphic.pna = Some(pna);
        vm.step_pna_playback(
            &mut scene,
            &mut Host,
            crate::StringLimits {
                max_expansions: 128,
                max_units: 32768,
            },
            16,
        )
        .unwrap();
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        vm.end_animation_dispatch_batch();
        let mut saved = vm.clone();
        let mut saved_scene = scene.clone();
        let id = vm.pending_animation_input().unwrap();
        let pc = vm.location().pc;
        assert!(!vm.interrupt_animation_waits(&mut scene, id + 1).unwrap());
        assert!(matches!(
            vm.interrupt_animation_waits(&mut scene, id),
            Err(AnimationError::UnsupportedInputContext {
                context: "input PNA",
                ..
            })
        ));
        assert_eq!(vm.location().pc, pc);
        assert_eq!(vm.pending_animation_input(), Some(id));
        assert!(vm.has_pending_pna_wait());
        assert_eq!(vm.animations.waiting, saved.animations.waiting);
        assert_eq!(
            vm.animations.input_registrations,
            saved.animations.input_registrations
        );
        for delta in [16, 184, 800] {
            assert_eq!(
                vm.advance_pna_animations(&mut scene, delta),
                saved.advance_pna_animations(&mut saved_scene, delta)
            );
            assert_eq!(
                vm.advance_animations(&mut scene, delta, 16, -1),
                saved.advance_animations(&mut saved_scene, delta, 16, -1)
            );
            assert_eq!(
                scene.layers[&vec![1]].payload.vectors,
                saved_scene.layers[&vec![1]].payload.vectors
            );
        }
    }

    #[test]
    fn multiple_layer_input_finishes_all_in_order_and_keeps_replay_and_clones() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for replay in [0, 1] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut scene = input_scene();
            let mut second = scene.layers[&vec![1]].clone();
            second.payload.animations = crate::PositionAnimationBank::default();
            second
                .payload
                .animations
                .register_channels(vec![2], 1, &[200.0, 40.0], AnimationCurve::Linear, 2000, 0)
                .unwrap();
            second.payload.animations.start(&[2], 0).unwrap();
            assert!(scene.insert_layer(vec![3], second).is_ok());
            if replay != 0 {
                let bank = &mut scene.layers.get_mut(&vec![1]).unwrap().payload.animations;
                *bank = crate::PositionAnimationBank::default();
                bank.register_channels(vec![2], 1, &[100.0, 20.0], AnimationCurve::Linear, 1000, 0)
                    .unwrap();
                bank.start(&[2], replay).unwrap();
            }
            // Seal A mode3 and B mode2 in one batch. A non-input timer remains
            // registered and must not prevent either animation selection.
            for layer in [1, 3] {
                vm.register_animation_wait(AnimationKey {
                    layer: vec![layer],
                    animation: vec![2],
                    context: -1,
                });
            }
            vm.end_animation_dispatch_batch();
            vm.timers
                .waiting
                .push_back(crate::timer_session::TimerWait {
                    name: vec![4],
                    accepts_input: false,
                    input_order: 0,
                    input_token: 1u64 << 62,
                });
            vm.advance_animations(&mut scene, 16, 16, -1);
            vm.advance_animations(&mut scene, 184, 16, -1);
            let id = vm.pending_animation_input().unwrap();
            let before = vm.clone();
            assert!(vm.interrupt_animation_waits(&mut scene, id).unwrap());
            assert_eq!(vm.animation_input_generation(), 1);
            assert_eq!(before.animation_input_generation(), 0);
            assert_eq!(vm.pending_animation_input(), None);
            assert_eq!(
                vm.animations
                    .input_registrations
                    .iter()
                    .map(|(key, order)| (key.layer.clone(), *order))
                    .collect::<Vec<_>>(),
                [(vec![1], None), (vec![3], None)]
            );
            assert!(vm.has_pending_timer_wait());
            let mut restored = vm.clone();
            let mut restored_scene = scene.clone();
            for (timeline, scene) in [(&mut vm, &mut scene), (&mut restored, &mut restored_scene)] {
                assert!(!timeline.interrupt_animation_waits(scene, id).unwrap());
                assert_eq!(timeline.animation_input_generation(), 1);
                assert_eq!(
                    timeline.advance_animations(scene, 16, 16, -1),
                    if replay == 0 { 2 } else { 1 }
                );
                assert_eq!(
                    scene.layers[&vec![1]].payload.vectors[0],
                    [100.0, 20.0, 0.0]
                );
                assert_eq!(
                    scene.layers[&vec![3]].payload.vectors[0],
                    [200.0, 40.0, 0.0]
                );
                assert!(timeline.has_pending_animation_wait());
                timeline
                    .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap();
                assert_eq!(timeline.has_pending_animation_wait(), replay != 0);
                if replay != 0 {
                    timeline.advance_animations(scene, 16, 16, -1);
                    assert!((scene.layers[&vec![1]].payload.vectors[0][0] - 101.6).abs() < 0.0001);
                    assert_eq!(timeline.advance_animations(scene, 984, 16, -1), 1);
                    timeline
                        .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap();
                    assert!(!timeline.has_pending_animation_wait());
                }
                assert!(timeline.has_pending_timer_wait());
            }
        }
    }

    #[test]
    fn text_registration_stops_animation_cascade_and_generation_changes_only_on_selection() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for text_order in [0, 1, 2] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut scene = input_scene();
            assert!(scene
                .insert_layer(vec![3], scene.layers[&vec![1]].clone())
                .is_ok());
            let wait = crate::TextWait {
                id: 0,
                from: 0,
                next_pc: 0,
            };
            vm.next_text_id = 1;
            vm.pending_text = Some(wait);
            for (index, layer) in [1, 3].into_iter().enumerate() {
                if index == text_order {
                    vm.text_input_order.insert(wait.id, vm.next_input_order);
                    vm.next_input_order += 1;
                }
                vm.register_animation_wait(AnimationKey {
                    layer: vec![layer],
                    animation: vec![2],
                    context: -1,
                });
            }
            if text_order == 2 {
                vm.text_input_order.insert(wait.id, vm.next_input_order);
                vm.next_input_order += 1;
            }
            vm.end_animation_dispatch_batch();
            let mut host = PageHost::default();
            vm.advance_text_with_animations(&mut scene, wait, &mut host)
                .unwrap();
            assert_eq!(host.0, 1);
            assert_eq!(vm.animation_input_generation(), u64::from(text_order != 0));
            vm.advance_animations(&mut scene, 16, 16, -1);
            for (index, layer) in [1, 3].into_iter().enumerate() {
                assert_eq!(
                    scene.layers[&vec![layer]].payload.vectors[0][0],
                    if index < text_order { 100.0 } else { 1.6 }
                );
            }
            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                .unwrap();
            assert_eq!(vm.pending_animation_input().is_some(), text_order < 2);
        }
    }

    fn register_input_timer_for_test(vm: &mut NativeScriptVm<'_, '_>) {
        vm.control.pc = 0;
        vm.callback_batch = true;
        let settings = crate::TimerSettings {
            speed: 0,
            fast: false,
        };
        vm.step_timer(|_| Ok::<_, ()>(vec![116]), settings).unwrap();
        vm.step_timer(|_| Ok::<_, ()>(vec![116]), settings).unwrap();
    }

    fn timer_input_program() -> Vec<u8> {
        let mut bytes = b"\x11t\0\0\0\0\0\0\x12t\0".to_vec();
        bytes[3..7].copy_from_slice(&2.0f32.to_le_bytes());
        bytes.extend([1, 0, 5]);
        bytes
    }

    #[derive(Default)]
    struct AsyncInputTransitionHost {
        resets: usize,
        clears: usize,
    }
    impl crate::TransitionCompletionHost for AsyncInputTransitionHost {
        fn clear_transition_capture(&mut self) {
            self.clears += 1;
        }
        fn has_mos(&mut self) -> bool {
            false
        }
        fn notify_mos(&mut self, _: bool) {}
        fn reset_special_layers(&mut self) {
            self.resets += 1;
        }
    }
    impl crate::TransitionHost for AsyncInputTransitionHost {
        type Error = ();
        fn prepare_transition_resources(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn capture_present(&self) -> bool {
            true
        }
        fn effect_available(&self, index: u16) -> bool {
            matches!(index, 0 | 22 | 38)
        }
        fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
            Ok(())
        }
        fn clear_captured_layer(&mut self) {
            self.clears += 1;
        }
    }
    fn async_input_transition_program() -> (Vec<u8>, usize, usize) {
        let mut bytes = timer_input_program();
        bytes[3..7].copy_from_slice(&1.0f32.to_le_bytes());
        bytes.pop();
        let transition_pc = bytes.len();
        bytes.extend([0x65, 0, 0, 0]);
        bytes.extend(1.0f32.to_le_bytes());
        bytes.extend(0.0f32.to_le_bytes());
        bytes.extend([0, 0]);
        let speaker_pc = bytes.len();
        bytes.extend([0x15, 0, 0]);
        (bytes, transition_pc, speaker_pc)
    }

    fn iyo_scale_input_program(next_layer: &[u8], history_limit: i16) -> (Vec<u8>, usize) {
        // IYO_12 1B8C5/1B90B/1B938/1B94C with the two indirect scales resolved.
        let mut bytes =
            b"\x65\x16\0\0\0\0\x40\x40\0\0\0\0\0\0\x47st01\0effect01\0\x02\0\x02\0".to_vec();
        let displacement = f32::from_bits(0xbd4cccc0);
        for value in [displacement, displacement, 0.0, 0.0, 3.0, 0.0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(b"\0\0\x48st01\0effect01\0\0\0\x02\0\0");
        let next_batch = bytes.len();
        bytes.push(0x57);
        bytes.extend(next_layer);
        bytes.push(0);
        bytes.extend(history_limit.to_le_bytes());
        (bytes, next_batch)
    }

    #[test]
    fn iyo_scale_input_rejects_unverified_following_history_parameters() {
        for (next_layer, limit) in [
            (b"st02".as_slice(), 0),
            (b"missing", 0),
            (b"st01", 1),
            (b"st01", -1),
            (b"", 0),
        ] {
            let (mut bytes, next_batch) = iyo_scale_input_program(next_layer, limit);
            if next_layer.is_empty() {
                bytes.truncate(next_batch); // The 48 wait is the final instruction.
            }
            let program = NativeProgram::decode(&bytes, 4).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.step_transition(
                &mut AsyncInputTransitionHost::default(),
                crate::TransitionSettings {
                    speed: 0,
                    first_tick_cap: 16,
                },
            )
            .unwrap();
            let mut scene = input_scene();
            let layer_name: Vec<_> = "st01".encode_utf16().collect();
            let mut layer = scene.layers[&vec![1]].clone();
            scene.clear_all_layers();
            layer.payload.animations = crate::PositionAnimationBank::default();
            layer.payload.vectors[2] = [1.05, 1.05, 1.0];
            assert!(scene
                .insert_layer(layer_name.clone(), layer.clone())
                .is_ok());
            assert!(scene
                .insert_layer("st02".encode_utf16().collect(), layer)
                .is_ok());
            for _ in 0..2 {
                vm.step_animation(
                    &mut scene,
                    |bytes| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect()),
                    || Ok(()),
                )
                .unwrap();
            }
            vm.advance_transition(2240);
            vm.advance_animations(&mut scene, 2240, 2240, -1);
            let token = vm.pending_animation_input().unwrap();
            let progress = vm.transition_progress();
            let scale = scene.layers[&layer_name].payload.vectors[2];
            assert!(
                matches!(
                    vm.interrupt_animation_waits(&mut scene, token),
                    Err(AnimationError::UnsupportedInputContext {
                        context: "transition",
                        ..
                    })
                ),
                "accepted unverified 57 layer={next_layer:?} limit={limit}"
            );
            assert_eq!(vm.animation_input_generation(), 0);
            assert_eq!(vm.pending_animation_input(), Some(token));
            assert_eq!(vm.transition_progress(), progress);
            assert_eq!(scene.layers[&layer_name].payload.vectors[2], scale);
            assert_eq!(vm.control.pc, next_batch);
        }
    }

    fn position_crop_input_program() -> (Vec<u8>, usize) {
        // CO_01 237/323/376/396 numeric contract; displacement is an explicit
        // resolved fixture, not the original script's indirect variable values.
        let mut bytes = b"\x65\x26\0\0".to_vec();
        bytes.extend(0.3f32.to_le_bytes());
        bytes.extend(0.0f32.to_le_bytes());
        bytes.extend(b"\0\0\x47st01\0effect01\0\x01\0\x02\0");
        for value in [160.0f32, 20.0, 0.0, 0.0, 0.4] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0, 0]);
        bytes.extend(0.0f32.to_le_bytes());
        bytes.extend(b"\x48st01\0effect01\0\0\0\x02\0\0");
        let next = bytes.len();
        bytes.extend(b"\x57st01\0\0\0");
        (bytes, next)
    }

    fn dual_position_fade_input_program() -> (Vec<u8>, usize) {
        // CO_01 28224..28456: retain maskC0 and indirect variable indices.
        let mut bytes = b"\x65\0\0\0".to_vec();
        bytes.extend(0.7f32.to_le_bytes());
        bytes.extend(0.0f32.to_le_bytes());
        bytes.extend([0, 0]);
        for (layer, mode) in [(b"bg01", 3), (b"st01", 2)] {
            bytes.push(0x47);
            bytes.extend(layer);
            bytes.extend(b"\0effect01\0\x01\0\x02\xc0");
            for value in [5.0f32, 6.0, 0.0, 0.0, 0.7] {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend([0, 0]);
            bytes.extend(0.0f32.to_le_bytes());
            bytes.push(0x48);
            bytes.extend(layer);
            bytes.extend(b"\0effect01\0\0\0");
            bytes.extend([mode, 0, 0]);
            bytes.push(0x57);
            bytes.extend(layer);
            bytes.extend([0, 0, 0]);
        }
        let next = bytes.len() - 8;
        (bytes, next)
    }

    fn dual_position_fade_vm<'p, 'b>(program: &'p NativeProgram<'b>) -> NativeScriptVm<'p, 'b> {
        let mut numbers = vec![0.0; 7];
        numbers[6] = 30.0;
        NativeScriptVm::new(
            NativeControlVm::with_numbers(program, vec![], numbers, 0).unwrap(),
            1,
        )
    }

    fn dual_position_fade_scene() -> SceneState<StandardGraphic<()>, ()> {
        let mut scene = input_scene();
        let mut layer = scene.layers[&vec![1]].clone();
        layer.payload.animations = crate::PositionAnimationBank::default();
        scene.clear_all_layers();
        for name in ["bg01", "st01"] {
            let mut layer = layer.clone();
            if name == "st01" {
                // Original opcode34 ST08A_M.PNA is a static PNA character,
                // not the Standard graphic used by the first synthetic repro.
                layer.payload.kind = crate::GraphicKind::Pna;
                layer.payload.pna = Some(crate::PnaAnimationBank::default());
            }
            assert!(scene
                .insert_layer(name.encode_utf16().collect(), layer)
                .is_ok());
        }
        scene
    }

    #[test]
    fn dual_position_fade_input_finishes_two_properties_and_leaves_transition_natural() {
        let (bytes, next) = dual_position_fade_input_program();
        let program = NativeProgram::decode(&bytes, 16).unwrap();
        let mut vm = dual_position_fade_vm(&program);
        vm.step_transition(
            &mut AsyncInputTransitionHost::default(),
            crate::TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            },
        )
        .unwrap();
        let mut scene = dual_position_fade_scene();
        for _ in 0..5 {
            vm.step_animation(
                &mut scene,
                |bytes| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect()),
                || Ok(()),
            )
            .unwrap();
        }
        for delta in [16, 84] {
            assert!(!vm.advance_transition(delta).completion_event);
            assert_eq!(vm.advance_animations(&mut scene, delta, 16, -1), 0);
        }
        let token = vm.pending_animation_input().unwrap();
        let saved = vm.clone();
        let positions: Vec<_> = scene
            .layer_order()
            .iter()
            .map(|name| scene.layer(name).unwrap().payload.vectors[0])
            .collect();
        assert!(!vm
            .interrupt_animation_waits(&mut scene, token + 999)
            .unwrap());
        assert_eq!(vm.control.pc, next);
        assert_eq!(vm.transition_progress(), saved.transition_progress());
        assert_eq!(vm.animations.waiting, saved.animations.waiting);
        assert_eq!(
            vm.animations.input_registrations,
            saved.animations.input_registrations
        );
        assert_eq!(
            vm.animation_input_generation(),
            saved.animation_input_generation()
        );
        assert_eq!(
            positions,
            scene
                .layer_order()
                .iter()
                .map(|name| scene.layer(name).unwrap().payload.vectors[0])
                .collect::<Vec<_>>()
        );
        let snapshot =
            crate::VmSnapshot::capture_with_program_ids(&vm, |_| Some("fixture".into())).unwrap();
        let snapshot: crate::VmSnapshot =
            bincode::deserialize(&bincode::serialize(&snapshot).unwrap()).unwrap();
        let restored = snapshot.restore(|_| Some(&program)).unwrap();
        for mut timeline in [vm, saved, restored] {
            let mut scene = scene.clone();
            assert!(timeline
                .interrupt_animation_waits(&mut scene, token)
                .unwrap());
            assert!(!timeline
                .interrupt_animation_waits(&mut scene, token)
                .unwrap());
            assert_eq!(timeline.control.pc, next);
            assert_eq!(
                timeline.transition_progress(),
                snapshot
                    .restore(|_| Some(&program))
                    .unwrap()
                    .transition_progress()
            );
            assert_eq!(
                positions,
                scene
                    .layer_order()
                    .iter()
                    .map(|name| scene.layer(name).unwrap().payload.vectors[0])
                    .collect::<Vec<_>>()
            );
            assert!(timeline.has_pending_animation_wait());
            assert_eq!(timeline.pending_animation_input(), None);
            let after =
                crate::VmSnapshot::capture_with_program_ids(&timeline, |_| Some("fixture".into()))
                    .unwrap();
            let after: crate::VmSnapshot =
                bincode::deserialize(&bincode::serialize(&after).unwrap()).unwrap();
            let restored_after = after.restore(|_| Some(&program)).unwrap();
            let cloned_after = timeline.clone();
            for mut timeline in [timeline, cloned_after, restored_after] {
                let mut scene = scene.clone();
                let progress = timeline.transition_progress();
                assert_eq!(timeline.advance_animations(&mut scene, 16, 16, -1), 2);
                for name in ["bg01", "st01"] {
                    assert_eq!(
                        scene.layers[&name.encode_utf16().collect::<Vec<_>>()]
                            .payload
                            .vectors[0],
                        [0.0, 30.0, 0.0]
                    );
                }
                let mut finished = Vec::new();
                assert_eq!(
                    timeline
                        .consume_animation_events(|layer, animation, context| {
                            finished.push((
                                String::from_utf16(layer).unwrap(),
                                String::from_utf16(animation).unwrap(),
                                context,
                            ));
                            Ok::<_, ()>(())
                        })
                        .unwrap(),
                    2
                );
                assert_eq!(
                    finished,
                    [
                        ("bg01".into(), "effect01".into(), -1),
                        ("st01".into(), "effect01".into(), -1)
                    ]
                );
                assert_eq!(timeline.control.pc, next);
                assert_eq!(timeline.transition_progress(), progress);
                assert!(!timeline.has_pending_animation_wait());
                assert!(!timeline.advance_transition(599).completion_event);
                assert!(timeline.advance_transition(1).completion_event);
                assert!(!timeline.advance_transition(16).completion_event);
                assert!(timeline
                    .consume_transition_completion(&mut AsyncInputTransitionHost::default(), true));
                assert!(!timeline
                    .consume_transition_completion(&mut AsyncInputTransitionHost::default(), true));
            }
        }
    }

    #[test]
    fn dual_position_fade_keeps_unknown_parameters_rejected_without_mutation() {
        for variant in [
            "effect",
            "transition duration",
            "curve",
            "animation duration",
            "displacement",
            "first mode",
            "history",
            "blocking",
            "same layer",
            "PNA playback",
            "first PNA",
            "movie",
        ] {
            let (mut bytes, next) = dual_position_fade_input_program();
            let decoded = NativeProgram::decode(&bytes, 16).unwrap();
            let first_start = decoded.instructions[2].pc;
            let second_commands: Vec<_> = decoded.instructions[4..=6]
                .iter()
                .map(|instruction| (instruction.pc, instruction.opcode))
                .collect();
            match variant {
                "effect" => bytes[1] = 38,
                "transition duration" => bytes[4..8].copy_from_slice(&0.6f32.to_le_bytes()),
                "curve" => bytes[31] = 0,
                "animation duration" => bytes[49..53].copy_from_slice(&0.6f32.to_le_bytes()),
                "displacement" => {
                    bytes[32] = 0;
                    bytes[33..37].copy_from_slice(&0.0f32.to_le_bytes());
                    bytes[37..41].copy_from_slice(&29.0f32.to_le_bytes());
                }
                "first mode" => bytes[first_start + 17] = 0,
                "history" => bytes[next + 6..next + 8].copy_from_slice(&1i16.to_le_bytes()),
                "blocking" | "PNA playback" | "first PNA" | "movie" => {}
                "same layer" => {
                    // Two distinct names on one object must not inherit the
                    // oracle's evidence for two independent layer objects.
                    for (pc, opcode) in second_commands {
                        bytes[pc + 1..pc + 5].copy_from_slice(b"bg01");
                        if opcode != 0x57 {
                            bytes[pc + 6..pc + 14].copy_from_slice(b"effect02");
                        }
                    }
                }
                _ => unreachable!(),
            }
            let program = NativeProgram::decode(&bytes, 16).unwrap();
            let mut vm = dual_position_fade_vm(&program);
            vm.step_transition(
                &mut AsyncInputTransitionHost::default(),
                crate::TransitionSettings {
                    speed: 0,
                    first_tick_cap: 16,
                },
            )
            .unwrap();
            let mut scene = dual_position_fade_scene();
            for _ in 0..5 {
                vm.step_animation(
                    &mut scene,
                    |bytes| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect()),
                    || Ok(()),
                )
                .unwrap();
            }
            if variant == "blocking" {
                vm.transition.waiting = true;
            }
            if variant == "PNA playback" {
                let bank = scene
                    .layers
                    .get_mut(&"st01".encode_utf16().collect::<Vec<_>>())
                    .unwrap()
                    .payload
                    .pna
                    .as_mut()
                    .unwrap();
                let name = "frame".encode_utf16().collect::<Vec<_>>();
                assert!(bank
                    .register(
                        name.clone(),
                        crate::PnaKey {
                            frame: 0,
                            fraction: 0.0,
                            flag: false
                        }
                    )
                    .unwrap());
                bank.play_once(&name, 1000, 0, 16).unwrap();
            }
            if variant == "first PNA" {
                let layer = &mut scene
                    .layers
                    .get_mut(&"bg01".encode_utf16().collect::<Vec<_>>())
                    .unwrap()
                    .payload;
                layer.kind = crate::GraphicKind::Pna;
                layer.pna = Some(crate::PnaAnimationBank::default());
            }
            if variant == "movie" {
                scene
                    .layers
                    .get_mut(&"st01".encode_utf16().collect::<Vec<_>>())
                    .unwrap()
                    .payload
                    .kind = crate::GraphicKind::Movie;
            }
            let token = vm.pending_animation_input().unwrap();
            let before = bincode::serialize(&(
                crate::VmSnapshot::capture_with_program_ids(&vm, |_| Some("fixture".into()))
                    .unwrap(),
                &scene,
            ))
            .unwrap();
            assert!(!vm
                .interrupt_animation_waits(&mut scene, token + 999)
                .unwrap());
            assert!(
                matches!(
                    vm.interrupt_animation_waits(&mut scene, token),
                    Err(AnimationError::UnsupportedInputContext {
                        context: "transition",
                        ..
                    })
                ),
                "{variant}"
            );
            assert_eq!(
                before,
                bincode::serialize(&(
                    crate::VmSnapshot::capture_with_program_ids(&vm, |_| Some("fixture".into()))
                        .unwrap(),
                    &scene
                ))
                .unwrap(),
                "{variant}"
            );
        }
    }

    #[test]
    fn parallel_context_still_rejects_matching_property_input() {
        let mut bytes = vec![0xe6];
        bytes.extend(10u32.to_le_bytes());
        bytes.extend(11u32.to_le_bytes());
        bytes.extend([0x2e; 3]);
        let program = NativeProgram::decode(&bytes, 8).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        vm.begin_parallel().unwrap();
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        vm.end_animation_dispatch_batch();
        let mut scene = input_scene();
        let before = vm.animations.input_registrations.clone();
        assert!(!vm.interrupt_animation_waits(&mut scene, 999).unwrap());
        assert!(matches!(
            vm.interrupt_animation_waits(&mut scene, 0),
            Err(AnimationError::UnsupportedInputContext {
                context: "parallel",
                ..
            })
        ));
        assert_eq!(vm.animations.input_registrations, before);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [0.0; 3]);
    }

    #[test]
    fn short_crop_input_keeps_unverified_parameter_combinations_rejected() {
        for variant in ["effect", "duration", "curve", "replay", "history"] {
            let (mut bytes, next) = position_crop_input_program();
            match variant {
                "effect" => bytes[1] = 0,
                "duration" => bytes[49..53].copy_from_slice(&0.5f32.to_le_bytes()),
                "curve" => bytes[31] = 0,
                "replay" => bytes[next - 5..next - 3].copy_from_slice(&1i16.to_le_bytes()),
                "history" => bytes[next + 6..next + 8].copy_from_slice(&1i16.to_le_bytes()),
                _ => unreachable!(),
            }
            let program = NativeProgram::decode(&bytes, 4).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.step_transition(
                &mut AsyncInputTransitionHost::default(),
                crate::TransitionSettings {
                    speed: 0,
                    first_tick_cap: 16,
                },
            )
            .unwrap();
            let mut scene = input_scene();
            let name: Vec<_> = "st01".encode_utf16().collect();
            let mut layer = scene.layers[&vec![1]].clone();
            layer.payload.animations = crate::PositionAnimationBank::default();
            scene.clear_all_layers();
            assert!(scene.insert_layer(name.clone(), layer).is_ok());
            for _ in 0..2 {
                vm.step_animation(
                    &mut scene,
                    |bytes| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect()),
                    || Ok(()),
                )
                .unwrap();
            }
            let token = vm.pending_animation_input().unwrap();
            let position = scene.layers[&name].payload.vectors[0];
            let progress = vm.transition_progress();
            assert!(
                matches!(
                    vm.interrupt_animation_waits(&mut scene, token),
                    Err(AnimationError::UnsupportedInputContext {
                        context: "transition",
                        ..
                    })
                ),
                "{variant}"
            );
            assert_eq!(vm.pending_animation_input(), Some(token), "{variant}");
            assert_eq!(vm.animation_input_generation(), 0, "{variant}");
            assert_eq!(vm.transition_progress(), progress, "{variant}");
            assert_eq!(
                scene.layers[&name].payload.vectors[0], position,
                "{variant}"
            );
        }
    }

    #[test]
    fn position_input_under_short_crop_finishes_only_property_on_next_frame() {
        let (bytes, next) = position_crop_input_program();
        let program = NativeProgram::decode(&bytes, 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = AsyncInputTransitionHost::default();
        vm.step_transition(
            &mut host,
            crate::TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            },
        )
        .unwrap();
        let mut scene = input_scene();
        let name: Vec<_> = "st01".encode_utf16().collect();
        let mut layer = scene.layers[&vec![1]].clone();
        layer.payload.animations = crate::PositionAnimationBank::default();
        scene.clear_all_layers();
        assert!(scene.insert_layer(name.clone(), layer).is_ok());
        let resolve = |bytes: &[u8]| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect());
        for _ in 0..2 {
            vm.step_animation(&mut scene, resolve, || Ok(())).unwrap();
        }
        for delta in [16, 84] {
            assert!(!vm.advance_transition(delta).completion_event);
            assert_eq!(vm.advance_animations(&mut scene, delta, 16, -1), 0);
        }
        let progress = vm.transition_progress();
        let position = scene.layers[&name].payload.vectors[0];
        let token = vm.pending_animation_input().unwrap();
        assert!(!vm.interrupt_animation_waits(&mut scene, token + 1).unwrap());
        assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
        assert_eq!(vm.control.pc, next);
        assert_eq!(vm.transition_progress(), progress);
        assert_eq!(scene.layers[&name].payload.vectors[0], position);
        assert!(vm.has_pending_animation_wait());
        assert_eq!(vm.pending_animation_input(), None);
        let mut cloned = vm.clone();
        let mut cloned_scene = scene.clone();
        for (timeline, scene) in [(&mut vm, &mut scene), (&mut cloned, &mut cloned_scene)] {
            assert_eq!(timeline.advance_animations(scene, 16, 16, -1), 1);
            assert_eq!(scene.layers[&name].payload.vectors[0], [160.0, 20.0, 0.0]);
            assert_eq!(timeline.transition_progress(), progress);
            assert_eq!(
                timeline
                    .consume_animation_events(|_, _, _| Ok::<_, ()>(()))
                    .unwrap(),
                1
            );
            assert!(!timeline.has_pending_animation_wait());
            assert!(!timeline.advance_transition(199).completion_event);
            assert!(timeline.advance_transition(1).completion_event);
            assert!(timeline.consume_transition_completion(&mut host, true));
        }
    }

    #[test]
    fn iyo_scale_input_finishes_only_property_wait_under_additive_flash() {
        let (bytes, next_batch) = iyo_scale_input_program(b"st01", 0);
        let program = NativeProgram::decode(&bytes, 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = AsyncInputTransitionHost::default();
        vm.step_transition(
            &mut host,
            crate::TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            },
        )
        .unwrap();
        let mut scene = input_scene();
        let layer_name: Vec<_> = "st01".encode_utf16().collect();
        let mut layer = scene.layers[&vec![1]].clone();
        scene.clear_all_layers();
        layer.payload.animations = crate::PositionAnimationBank::default();
        layer.payload.vectors[2] = [1.05, 1.05, 1.0];
        assert!(scene.insert_layer(layer_name.clone(), layer).is_ok());
        let resolve = |bytes: &[u8]| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect());
        for _ in 0..2 {
            vm.step_animation(&mut scene, resolve, || Ok(())).unwrap();
        }
        for _ in 0..140 {
            assert!(!vm.advance_transition(16).completion_event);
            assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
        }
        let progress = vm.transition_progress();
        let scale = scene.layers[&layer_name].payload.vectors[2];
        let token = vm.pending_animation_input().unwrap();
        let mut unsupported = vm.clone();
        let mut unsupported_scene = scene.clone();
        unsupported_scene
            .layers
            .get_mut(&layer_name)
            .unwrap()
            .payload
            .animations
            .register_channels(
                "effect01".encode_utf16().collect(),
                5,
                &[0.25],
                AnimationCurve::Decelerating,
                3000,
                0,
            )
            .unwrap();
        assert!(matches!(
            unsupported.interrupt_animation_waits(&mut unsupported_scene, token),
            Err(AnimationError::UnsupportedInputContext {
                context: "transition",
                ..
            })
        ));
        assert_eq!(unsupported.pending_animation_input(), Some(token));
        assert_eq!(unsupported.transition_progress(), progress);
        assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
        assert!(!vm.interrupt_animation_waits(&mut scene, token).unwrap());
        assert_eq!(vm.animation_input_generation(), 1);
        assert_eq!(scene.layers[&layer_name].payload.vectors[2], scale);
        assert_eq!(vm.transition_progress(), progress);
        assert!(vm.has_pending_animation_wait());
        assert!(!vm.transition_wait_blocks_dispatch());
        assert_eq!(vm.control.pc, next_batch);
        assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 1);
        assert_eq!(scene.layers[&layer_name].payload.vectors[2], [1.0; 3]);
        let mut finished = Vec::new();
        assert_eq!(
            vm.consume_animation_events(|layer, animation, context| {
                finished.push((layer.to_vec(), animation.to_vec(), context));
                Ok::<_, ()>(())
            })
            .unwrap(),
            1
        );
        assert_eq!(
            finished,
            [(layer_name, "effect01".encode_utf16().collect(), -1)]
        );
        assert!(!vm.has_pending_animation_wait());
        assert!(!vm.advance_transition(16).completion_event);
        assert!(vm.transition_progress().unwrap() > progress.unwrap());
        assert!(!vm.consume_transition_completion(&mut host, true));
        assert!(matches!(
            vm.step_animation(&mut scene, resolve, || Ok(())).unwrap(),
            ScriptStepOutcome::Control(StepOutcome::Advanced { opcode: 0x57, .. })
        ));
        assert!(vm.advance_transition(744).completion_event);
        assert!(vm.consume_transition_completion(&mut host, true));
    }
    fn start_async_input_transition(
        vm: &mut NativeScriptVm<'_, '_>,
        transition_pc: usize,
    ) -> AsyncInputTransitionHost {
        vm.control.pc = transition_pc;
        let mut host = AsyncInputTransitionHost::default();
        vm.step_transition(
            &mut host,
            crate::TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            },
        )
        .unwrap();
        assert!(!vm.advance_transition(16).completion_event);
        assert!(!vm.advance_transition(184).completion_event);
        host
    }

    #[test]
    fn async_transition_timer_input_keeps_clock_pc_and_mode0_animation_until_natural_completion() {
        let (bytes, transition_pc, speaker_pc) = async_input_transition_program();
        let program = NativeProgram::decode(&bytes, 4).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        vm.set_timer_input_enabled(true);
        let mut host = start_async_input_transition(&mut vm, transition_pc);
        register_input_timer_for_test(&mut vm);
        vm.callback_batch = false;
        vm.control.pc = speaker_pc;
        let mut scene = input_scene();
        vm.advance_animations(&mut scene, 200, 1000, -1);
        let position = scene.layers[&vec![1]].payload.vectors[0];
        let progress = vm.transition_progress();
        let token = vm.pending_animation_input().unwrap();
        assert!(!vm.interrupt_animation_waits(&mut scene, token + 1).unwrap());
        assert!(vm.interrupt_animation_waits(&mut scene, token).unwrap());
        assert_eq!(vm.control.pc, speaker_pc);
        assert_eq!(vm.transition_progress(), progress);
        assert!(vm.transition_active());
        assert!(!vm.transition_wait_blocks_dispatch());
        assert!(!vm.has_pending_timer_wait());
        assert!(vm.timers().get(&[116]).is_none());
        assert_eq!(vm.consume_timer_events(), 0);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], position);
        assert_eq!(vm.animation_input_generation(), 1);
        assert!(!vm.consume_transition_completion(&mut host, true));
        assert_eq!((host.resets, host.clears), (0, 0));
        vm.advance_animations(&mut scene, 16, 1000, -1);
        assert!(scene.layers[&vec![1]].payload.vectors[0][0] < 100.0);
        assert!(!vm.advance_transition(799).completion_event);
        assert!(!vm.consume_transition_completion(&mut host, true));
        assert!(vm.advance_transition(1).completion_event);
        assert!(vm.consume_transition_completion(&mut host, true));
        assert!(!vm.transition_active());
        assert_eq!((host.resets, host.clears), (1, 0));
        assert_eq!(vm.control.pc, speaker_pc);
    }

    #[test]
    fn async_transition_input_still_rejects_blocking_property_and_pna_combinations() {
        let (bytes, transition_pc, _) = async_input_transition_program();
        let program = NativeProgram::decode(&bytes, 4).unwrap();
        for kind in ["blocking", "property", "pna"] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(true);
            vm.set_pna_input_enabled(true);
            start_async_input_transition(&mut vm, transition_pc);
            if kind == "property" {
                vm.register_animation_wait(AnimationKey {
                    layer: vec![1],
                    animation: vec![2],
                    context: -1,
                });
                vm.end_animation_dispatch_batch();
            }
            if kind == "pna" {
                vm.register_pna_wait(vec![7], vec![8], true);
            }
            register_input_timer_for_test(&mut vm);
            vm.callback_batch = false;
            vm.transition.waiting = kind == "blocking";
            let token = vm.pending_animation_input().unwrap();
            let waiting = vm.timers.waiting.clone();
            let progress = vm.transition_progress();
            let mut scene = input_scene();
            assert!(matches!(
                vm.interrupt_animation_waits(&mut scene, token),
                Err(AnimationError::UnsupportedInputContext {
                    context: "transition",
                    ..
                })
            ));
            assert_eq!(vm.pending_animation_input(), Some(token));
            assert_eq!(vm.timers.waiting, waiting);
            assert_eq!(vm.transition_progress(), progress);
            assert_eq!(vm.animation_input_generation(), 0);
        }
    }

    #[test]
    fn timer_selection_stops_animation_cascade_and_has_fresh_opaque_token() {
        let bytes = timer_input_program();
        let program = NativeProgram::decode(&bytes, 3).unwrap();
        for timer_position in [0, 1, 2] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(true);
            let mut scene = input_scene();
            assert!(scene
                .insert_layer(vec![3], scene.layers[&vec![1]].clone())
                .is_ok());
            for (index, layer) in [1, 3].into_iter().enumerate() {
                if index == timer_position {
                    register_input_timer_for_test(&mut vm);
                }
                vm.register_animation_wait(AnimationKey {
                    layer: vec![layer],
                    animation: vec![2],
                    context: -1,
                });
            }
            if timer_position == 2 {
                register_input_timer_for_test(&mut vm);
            }
            vm.end_animation_dispatch_batch();
            let timer_token = vm.timers.waiting.front().unwrap().input_token;
            let token = vm.pending_animation_input().unwrap();
            assert_eq!(token, if timer_position == 0 { timer_token } else { 0 });
            let mut restored = vm.clone();
            let mut restored_scene = scene.clone();
            for (timeline, scene) in [(&mut vm, &mut scene), (&mut restored, &mut restored_scene)] {
                assert!(timeline.interrupt_animation_waits(scene, token).unwrap());
                assert_eq!(timeline.animation_input_generation(), 1);
                assert!(!timeline.has_pending_timer_wait());
                assert!(timeline.timers().get(&[116]).is_none());
                assert_eq!(timeline.consume_timer_events(), 0);
                assert!(!timeline.interrupt_animation_waits(scene, token).unwrap());
                timeline.advance_animations(scene, 16, 16, -1);
                for (index, layer) in [1, 3].into_iter().enumerate() {
                    assert_eq!(
                        scene.layers[&vec![layer]].payload.vectors[0][0],
                        if index < timer_position { 100.0 } else { 1.6 }
                    );
                }
                assert_eq!(
                    timeline.pending_animation_input(),
                    if timer_position < 2 {
                        Some(timer_position as u64)
                    } else {
                        None
                    }
                );
            }
        }
    }

    #[test]
    fn timer_input_retains_current_page_and_callback_registration_order_without_host_effects() {
        let bytes = timer_input_program();
        let program = NativeProgram::decode(&bytes, 3).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        vm.set_timer_input_enabled(true);
        register_input_timer_for_test(&mut vm);
        let old = crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        };
        let displayed = crate::TextWait { id: 1, ..old };
        vm.callback_text_waits.push_back(old);
        vm.pending_text = Some(displayed);
        vm.next_text_id = 2;
        vm.text_input_order.insert(old.id, 0);
        vm.text_input_order.insert(displayed.id, 1);
        vm.next_input_order = 2;
        let mut scene = input_scene();
        let mut saved = vm.clone();
        for timeline in [&mut vm, &mut saved] {
            let mut host = PageHost::default();
            let crate::TextAdvance::Retained { wait } = timeline
                .advance_text_with_animations(&mut scene, displayed, &mut host)
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(wait.id, 2);
            assert_eq!(timeline.callback_text_waits, VecDeque::from([old]));
            assert_eq!(timeline.text_input_order.get(&wait.id), Some(&1));
            assert_eq!(timeline.text_input_order.get(&old.id), Some(&0));
            assert_eq!(timeline.animation_input_generation(), 1);
            assert!(!timeline.has_pending_timer_wait());
            assert_eq!(host.0, 0);
            assert_eq!(
                timeline
                    .advance_text_with_animations(&mut scene, displayed, &mut host)
                    .unwrap(),
                crate::TextAdvance::Ignored
            );
            assert!(matches!(
                timeline
                    .advance_text_with_animations(&mut scene, wait, &mut host)
                    .unwrap(),
                crate::TextAdvance::StillWaiting { .. }
            ));
        }
    }

    #[test]
    fn timer_capability_preserves_legacy_animation_orders_and_natural_timer_tokens() {
        let bytes = timer_input_program();
        let program = NativeProgram::decode(&bytes, 3).unwrap();
        for enabled in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(enabled);
            register_input_timer_for_test(&mut vm);
            assert_eq!(vm.next_input_order, 0);
            assert_eq!(vm.next_text_id, 0);
            let timer_token = vm.timers.waiting.front().unwrap().input_token;
            assert_eq!(vm.pending_animation_input(), enabled.then_some(timer_token));
            vm.register_animation_wait(AnimationKey {
                layer: vec![1],
                animation: vec![2],
                context: -1,
            });
            vm.end_animation_dispatch_batch();
            assert_eq!(
                vm.animations.input_registrations.front().unwrap().1,
                Some(0)
            );
            assert_eq!(vm.next_input_order, 1);
            assert_eq!(vm.next_text_id, 0);
            assert_eq!(vm.advance_timers(2000), 1);
            assert_eq!(vm.consume_timer_events(), 1);
            assert_eq!(vm.pending_animation_input(), Some(0));
            let mut scene = input_scene();
            assert!(!vm
                .interrupt_animation_waits(&mut scene, timer_token)
                .unwrap());
            assert_eq!(vm.pending_animation_input(), Some(0));
        }
    }

    #[test]
    fn repeated_exact_animation_key_remains_explicitly_unsupported() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut scene = input_scene();
        for animation in [2, 2] {
            vm.register_animation_wait(AnimationKey {
                layer: vec![1],
                animation: vec![animation],
                context: -1,
            });
        }
        vm.end_animation_dispatch_batch();
        let saved = vm.clone();
        assert!(
            matches!(vm.interrupt_animation_waits(&mut scene, 0), Err(AnimationError::UnsupportedInput { registrations, .. }) if registrations.len() == 2)
        );
        assert_eq!(vm.animations.waiting, saved.animations.waiting);
        assert_eq!(
            vm.animations.input_registrations,
            saved.animations.input_registrations
        );
        assert_eq!(vm.animation_input_generation(), 0);
        assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0][0], 1.6);
    }

    #[test]
    fn text_input_change_query_uses_registration_order_without_mutating_waits() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for text_position in [0, 1, 2] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let displayed = crate::TextWait {
                id: 0,
                from: 0,
                next_pc: 0,
            };
            vm.pending_text = Some(displayed);
            for (index, layer) in [1, 3].into_iter().enumerate() {
                if index == text_position {
                    vm.text_input_order.insert(0, vm.next_input_order);
                    vm.next_input_order += 1;
                }
                vm.register_animation_wait(AnimationKey {
                    layer: vec![layer],
                    animation: vec![2],
                    context: -1,
                });
            }
            if text_position == 2 {
                vm.text_input_order.insert(0, vm.next_input_order);
                vm.next_input_order += 1;
            }
            vm.end_animation_dispatch_batch();
            let saved = vm.clone();
            assert_eq!(vm.text_input_changes_waits(displayed), text_position != 0);
            assert!(!vm.text_input_changes_waits(crate::TextWait {
                id: 999,
                ..displayed
            }));
            assert_eq!(vm.pending_text(), saved.pending_text());
            assert_eq!(vm.animations.waiting, saved.animations.waiting);
            assert_eq!(
                vm.animations.input_registrations,
                saved.animations.input_registrations
            );
            assert_eq!(vm.text_input_order, saved.text_input_order);
            assert_eq!(vm.next_input_order, saved.next_input_order);
            assert_eq!(vm.next_text_id, saved.next_text_id);
            assert_eq!(vm.animation_input_generation(), 0);
            // Already-selected animation registrations no longer intercept text.
            for (_, order) in &mut vm.animations.input_registrations {
                *order = None;
            }
            assert!(!vm.text_input_changes_waits(displayed));
        }
    }

    #[test]
    fn text_input_change_query_respects_timer_modes_capability_and_first_callback_text() {
        for (mode, enabled) in [(0, false), (0, true), (1, false), (1, true)] {
            let mut bytes = timer_input_program();
            let index = bytes.len() - 3;
            bytes[index] = mode;
            let program = NativeProgram::decode(&bytes, 3).unwrap();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(enabled);
            register_input_timer_for_test(&mut vm);
            let displayed = crate::TextWait {
                id: 1,
                from: 0,
                next_pc: 0,
            };
            vm.pending_text = Some(displayed);
            vm.text_input_order.insert(displayed.id, 1);
            assert_eq!(vm.text_input_changes_waits(displayed), mode == 1 && enabled);
            // The oldest callback text consumes input before a later timer or
            // animation, even though the current displayed page is newer.
            vm.timers.waiting.front_mut().unwrap().input_order = 1;
            let old = crate::TextWait { id: 0, ..displayed };
            vm.callback_text_waits.push_back(old);
            vm.text_input_order.insert(old.id, 0);
            vm.next_input_order = 1;
            vm.register_animation_wait(AnimationKey {
                layer: vec![1],
                animation: vec![2],
                context: -1,
            });
            assert!(!vm.text_input_changes_waits(displayed));
            assert_eq!(vm.callback_text_waits, VecDeque::from([old]));
            vm.callback_text_waits.clear();
            assert_eq!(vm.text_input_changes_waits(displayed), mode == 1 && enabled);
            vm.text_input_order.insert(displayed.id, 2);
            assert!(vm.text_input_changes_waits(displayed));
        }
    }

    #[test]
    fn text_input_change_query_keeps_parallel_root_input_independent() {
        let mut bytes = vec![5; 11614];
        bytes[10870] = 0xe6;
        bytes[10871..10875].copy_from_slice(&11190u32.to_le_bytes());
        bytes[10875..10879].copy_from_slice(&11613u32.to_le_bytes());
        let program = NativeProgram::decode(&bytes, bytes.len()).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 10870).unwrap(), 1);
        vm.begin_parallel().unwrap();
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        let displayed = crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        };
        vm.pending_text = Some(displayed);
        vm.text_input_order.insert(displayed.id, 1);
        assert!(!vm.text_input_changes_waits(displayed));
        assert!(vm.parallel_active());
        assert_eq!(vm.animation_input_generation(), 0);
    }

    #[test]
    fn same_layer_names_keep_independent_channels_replays_events_and_clones() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for long in [false, true] {
            for disjoint in [false, true] {
                for (a_replays, b_replays) in [(0, 0), (1, 0), (1, 1)] {
                    let names: [Vec<u16>; 2] = if long {
                        ["animation_alpha_long", "animation_beta_long"]
                    } else {
                        ["a", "b"]
                    }
                    .map(|name| name.encode_utf16().collect());
                    let mut vm =
                        NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
                    let mut scene = input_scene();
                    let graphic = &mut scene.layers.get_mut(&vec![1]).unwrap().payload;
                    graphic.vectors[2] = [0.0; 3];
                    graphic.animations = crate::PositionAnimationBank::default();
                    for (index, (channel, displacement, replays)) in [
                        (1, [100.0, 20.0], a_replays),
                        (if disjoint { 3 } else { 1 }, [200.0, 20.0], b_replays),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        graphic
                            .animations
                            .register_channels(
                                names[index].clone(),
                                channel,
                                &displacement,
                                AnimationCurve::Linear,
                                1000,
                                0,
                            )
                            .unwrap();
                        graphic.animations.start(&names[index], replays).unwrap();
                        vm.register_animation_wait(AnimationKey {
                            layer: vec![1],
                            animation: names[index].clone(),
                            context: -1,
                        });
                    }
                    vm.end_animation_dispatch_batch();
                    vm.advance_animations(&mut scene, 16, 16, -1);
                    vm.advance_animations(&mut scene, 184, 16, -1);
                    assert_eq!(
                        scene.layers[&vec![1]].payload.vectors[0],
                        if disjoint {
                            [20.0, 4.0, 0.0]
                        } else {
                            [60.0, 8.0, 0.0]
                        }
                    );
                    let before = vm.clone();
                    let before_scene = scene.clone();
                    assert!(vm.interrupt_animation_waits(&mut scene, 0).unwrap());
                    assert_eq!(vm.pending_animation_input(), None);
                    assert_eq!(vm.animation_input_generation(), 1);
                    let mut restored = vm.clone();
                    let mut restored_scene = scene.clone();
                    for (timeline, scene) in
                        [(&mut vm, &mut scene), (&mut restored, &mut restored_scene)]
                    {
                        assert!(!timeline.interrupt_animation_waits(scene, 0).unwrap());
                        assert_eq!(
                            timeline.advance_animations(scene, 16, 16, -1),
                            usize::from(a_replays == 0) + usize::from(b_replays == 0)
                        );
                        assert_eq!(
                            scene.layers[&vec![1]].payload.vectors[0],
                            if disjoint {
                                [100.0, 20.0, 0.0]
                            } else {
                                [300.0, 40.0, 0.0]
                            }
                        );
                        if disjoint {
                            assert_eq!(
                                scene.layers[&vec![1]].payload.vectors[2],
                                [200.0, 20.0, 0.0]
                            );
                        }
                        let mut completed = Vec::new();
                        timeline
                            .consume_animation_events(|_, animation, _| {
                                completed.push(animation.to_vec());
                                Ok::<(), ()>(())
                            })
                            .unwrap();
                        assert_eq!(
                            completed,
                            names
                                .iter()
                                .zip([a_replays, b_replays])
                                .filter(|(_, repeats)| *repeats == 0)
                                .map(|(name, _)| name.clone())
                                .collect::<Vec<_>>()
                        );
                        assert_eq!(
                            timeline.has_pending_animation_wait(),
                            a_replays != 0 || b_replays != 0
                        );
                        timeline.advance_animations(scene, 16, 16, -1);
                        timeline.advance_animations(scene, 984, 16, -1);
                        timeline
                            .consume_animation_events(|_, animation, _| {
                                completed.push(animation.to_vec());
                                Ok::<(), ()>(())
                            })
                            .unwrap();
                        assert!(!timeline.has_pending_animation_wait());
                        assert_eq!(completed.len(), 2);
                        assert_eq!(
                            completed.iter().filter(|name| **name == names[0]).count(),
                            1
                        );
                        assert_eq!(
                            completed.iter().filter(|name| **name == names[1]).count(),
                            1
                        );
                        assert_eq!(
                            scene.layers[&vec![1]].payload.vectors[0],
                            if disjoint {
                                [
                                    100.0 * (1.0 + f32::from(a_replays)),
                                    20.0 * (1.0 + f32::from(a_replays)),
                                    0.0,
                                ]
                            } else {
                                [
                                    300.0
                                        + 100.0 * f32::from(a_replays)
                                        + 200.0 * f32::from(b_replays),
                                    40.0 + 20.0 * f32::from(a_replays + b_replays),
                                    0.0,
                                ]
                            }
                        );
                        if disjoint {
                            assert_eq!(
                                scene.layers[&vec![1]].payload.vectors[2],
                                [
                                    200.0 * (1.0 + f32::from(b_replays)),
                                    20.0 * (1.0 + f32::from(b_replays)),
                                    0.0
                                ]
                            );
                        }
                    }
                    assert_eq!(before.pending_animation_input(), Some(0));
                    assert_eq!(before.animation_input_generation(), 0);
                    assert_eq!(
                        before_scene.layers[&vec![1]].payload.vectors[0],
                        if disjoint {
                            [20.0, 4.0, 0.0]
                        } else {
                            [60.0, 8.0, 0.0]
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn gesture_finishes_earlier_animation_but_wait_survives_until_event() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        };
        vm.register_animation_wait(key.clone());
        vm.end_animation_dispatch_batch();
        let displayed = crate::TextWait {
            id: vm.next_text_id,
            from: 0,
            next_pc: 0,
        };
        vm.next_text_id += 1;
        vm.pending_text = Some(displayed);
        vm.text_input_order
            .insert(displayed.id, vm.next_input_order);
        assert_eq!(displayed.id, 0); // Animation registration never shifts legacy UI tokens.
        let mut before = vm.clone();
        let mut scene = input_scene();
        let mut host = PageHost::default();
        assert_eq!(
            vm.advance_text_with_animations(&mut scene, displayed, &mut host)
                .unwrap(),
            crate::TextAdvance::Resumed { pc: 0 }
        );
        assert_eq!(host.0, 1);
        assert!(vm.has_pending_animation_wait());
        assert_eq!(vm.animations.input_registrations.front().unwrap().1, None);
        assert_eq!(before.animations.input_registrations.len(), 1);
        assert_eq!(
            vm.advance_text_with_animations(&mut scene, displayed, &mut host)
                .unwrap(),
            crate::TextAdvance::Ignored
        );
        let mut after = vm.clone();
        vm.animations.events.push_back(key.clone());
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert!(!vm.has_pending_animation_wait());
        assert!(after.has_pending_animation_wait());
        after.animations.events.push_back(key);
        after
            .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert!(!after.has_pending_animation_wait());
        assert!(before
            .advance_text_with_animations(&mut scene, displayed, &mut host)
            .is_ok());
    }

    #[test]
    fn cancelled_child_animation_registration_keeps_tracks_and_queued_events() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        };
        vm.register_animation_wait(key.clone());
        vm.end_animation_dispatch_batch();
        vm.register_animation_wait(AnimationKey {
            layer: vec![3],
            ..key.clone()
        });
        // A notification queued before cancellation must still reach its cleanup boundary.
        vm.animations.events.push_back(key.clone());
        let mut scene = input_scene();
        assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
        assert_eq!(vm.advance_animations(&mut scene, 184, 16, -1), 0);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [20.0, 4.0, 0.0]);

        // This is the same boundary called by parallel child cancellation.
        vm.animations.cancel_wait_registrations();
        assert!(!vm.has_pending_animation_wait());
        assert!(vm.animations.same_batch_waits.is_empty());
        assert!(vm.animations.input_registrations.is_empty());
        assert_eq!(vm.animations.events, VecDeque::from([key.clone()]));
        assert!(scene.layers[&vec![1]].payload.animations.is_running());

        let displayed = crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        };
        vm.pending_text = Some(displayed);
        vm.next_text_id = 1;
        vm.text_input_order
            .insert(displayed.id, vm.next_input_order);
        let mut host = PageHost::default();
        assert_eq!(
            vm.advance_text_with_animations(&mut scene, displayed, &mut host)
                .unwrap(),
            crate::TextAdvance::Resumed { pc: 0 }
        );
        assert_eq!(host.0, 1);
        assert_eq!(vm.advance_animations(&mut scene, 16, 16, -1), 0);
        assert_eq!(scene.layers[&vec![1]].payload.vectors[0], [21.6, 4.32, 0.0]);
        let mut notifications = Vec::new();
        assert_eq!(
            vm.consume_animation_events(|layer, animation, context| {
                notifications.push((layer.to_vec(), animation.to_vec(), context));
                Ok::<(), ()>(())
            })
            .unwrap(),
            1
        );
        assert_eq!(notifications, vec![(key.layer, key.animation, -1)]);
        assert_eq!(vm.advance_animations(&mut scene, 784, 16, -1), 1);
        assert_eq!(
            scene.layers[&vec![1]].payload.vectors[0],
            [100.0, 20.0, 0.0]
        );
        assert_eq!(
            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                .unwrap(),
            1
        );
        assert!(!vm.has_pending_animation_wait());
    }

    #[test]
    fn completion_of_noninput_registration_keeps_later_same_name_input() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        };
        vm.animations.waiting = Some(vec![key.clone()]);
        vm.animations
            .input_registrations
            .push_back((key.clone(), None));
        vm.register_animation_wait(key.clone());
        vm.end_animation_dispatch_batch();
        vm.animations.events.push_back(key.clone());
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert_eq!(vm.animations.waiting, Some(vec![key.clone()]));
        assert_eq!(
            vm.animations.input_registrations,
            VecDeque::from([(key, Some(0))])
        );
    }

    #[test]
    fn rearming_text_token_preserves_registration_order_against_later_animation() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let old = crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        };
        let displayed = crate::TextWait { id: 1, ..old };
        vm.callback_text_waits.push_back(old);
        vm.pending_text = Some(displayed);
        vm.next_text_id = 2;
        vm.next_input_order = 2;
        vm.text_input_order.insert(0, 0);
        vm.text_input_order.insert(1, 1);
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        vm.end_animation_dispatch_batch();
        let mut scene: SceneState<StandardGraphic<()>, ()> = SceneState::default();
        let mut host = PageHost::default();
        let crate::TextAdvance::StillWaiting { wait } = vm
            .advance_text_with_animations(&mut scene, displayed, &mut host)
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(wait.id, 2);
        assert_eq!(vm.text_input_order.get(&wait.id), Some(&1));
        let mut saved = vm.clone();
        for timeline in [&mut vm, &mut saved] {
            assert_eq!(
                timeline
                    .advance_text_with_animations(&mut scene, wait, &mut host)
                    .unwrap(),
                crate::TextAdvance::Resumed { pc: 0 }
            );
            assert_eq!(timeline.animations.input_registrations.len(), 1);
        }
    }

    #[test]
    fn missing_selected_animation_layer_rejects_before_page_effects() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        for layer in [1, 3] {
            vm.register_animation_wait(AnimationKey {
                layer: vec![layer],
                animation: vec![2],
                context: -1,
            });
        }
        let displayed = crate::TextWait {
            id: 2,
            from: 0,
            next_pc: 0,
        };
        vm.pending_text = Some(displayed);
        vm.text_input_order.insert(displayed.id, 2);
        let mut scene: SceneState<StandardGraphic<()>, ()> = SceneState::default();
        let mut host = PageHost::default();
        assert!(matches!(
            vm.advance_text_with_animations(&mut scene, displayed, &mut host),
            Err(AnimationError::UnsupportedInput { pc: 0, .. })
        ));
        assert_eq!(host.0, 0);
        assert_eq!(vm.pending_text(), Some(displayed));
        assert_eq!(vm.animations.input_registrations.len(), 2);
    }

    #[test]
    fn completion_requires_both_names_and_exact_context_as_in_native_matcher() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for line in
            include_str!("../../../tests/compatibility/ws2-animation-match-evidence.txt").lines()
        {
            let v: Vec<u32> = line
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.animations.waiting = Some(vec![AnimationKey {
                layer: vec![1],
                animation: vec![2],
                context: -1,
            }]);
            vm.animations.events.push_back(AnimationKey {
                layer: vec![if v[0] == 1 { 1 } else { 3 }],
                animation: vec![if v[1] == 1 { 2 } else { 3 }],
                context: if v[2] == 1 { -1 } else { 0 },
            });
            assert_eq!(
                vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap(),
                1
            );
            assert_eq!(u32::from(vm.animations.waiting.is_some()), v[3]);
            assert_eq!(
                vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap(),
                0
            );
        }
    }
    #[test]
    fn layer_cancellation_removes_registrations_but_keeps_completion_notifications() {
        let key = |layer| AnimationKey {
            layer: vec![layer],
            animation: vec![1],
            context: -1,
        };
        let mut session = AnimationSession {
            waiting: Some(vec![key(97), key(99)]),
            same_batch_waits: vec![key(97), key(99)],
            events: VecDeque::from([key(97)]),
            input_registrations: VecDeque::new(),
            input_generation: 0,
        };
        session.cancel_layer_registrations(&[97]);
        assert_eq!(session.waiting, Some(vec![key(99)]));
        assert_eq!(session.same_batch_waits, vec![key(99)]);
        assert_eq!(session.events, VecDeque::from([key(97)]));
        session.cancel_layer_registrations(&[99]);
        assert!(session.waiting.is_none());
        assert!(session.same_batch_waits.is_empty());
    }
    #[test]
    fn callback_batches_merge_animation_waits_and_consume_matching_fifo() {
        let program = NativeProgram::decode(&[0x05], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
        let key = |layer| AnimationKey {
            layer: vec![layer],
            animation: vec![2],
            context: -1,
        };
        vm.animations.waiting = Some(vec![key(1)]);
        vm.callback_batch = true;
        assert!(!vm.animation_wait_blocks_dispatch());
        vm.animations.same_batch_waits.extend([key(3), key(1)]);
        vm.end_animation_dispatch_batch();
        assert_eq!(vm.animations.waiting, Some(vec![key(1), key(3), key(1)]));
        vm.finish_callback_batch();
        assert!(vm.animation_wait_blocks_dispatch());
        let mut saved = vm.clone();
        for (layer, remaining) in [(1, vec![key(3), key(1)]), (3, vec![key(1)])] {
            vm.animations.events.push_back(key(layer));
            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                .unwrap();
            assert_eq!(vm.animations.waiting, Some(remaining));
        }
        vm.animations.events.push_back(key(1));
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert!(!vm.has_pending_animation_wait());
        assert_eq!(saved.animations.waiting.as_ref().unwrap().len(), 3);
        saved.animations.events.push_back(key(3));
        saved
            .consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert_eq!(saved.animations.waiting, Some(vec![key(1), key(1)]));
    }

    #[test]
    fn completion_searches_old_then_unsealed_waits_without_losing_new_events() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let key = |layer| AnimationKey {
            layer: vec![layer],
            animation: vec![2],
            context: -1,
        };
        vm.animations.waiting = Some(vec![key(1)]);
        vm.animations.same_batch_waits = vec![key(3), key(1)];
        // A newly registered mode-3 animation can complete before the old wait.
        vm.animations.events.push_back(key(3));
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert_eq!(vm.animations.waiting, Some(vec![key(1)]));
        assert_eq!(vm.animations.same_batch_waits, vec![key(1)]);
        // Identical keys consume the older registration first, exactly once.
        vm.animations.events.push_back(key(1));
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert!(vm.animations.waiting.is_none());
        assert_eq!(vm.animations.same_batch_waits, vec![key(1)]);
        vm.end_animation_dispatch_batch();
        assert_eq!(vm.animations.waiting, Some(vec![key(1)]));
        vm.animations.events.push_back(key(1));
        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
            .unwrap();
        assert!(!vm.has_pending_animation_wait());
        assert!(vm.animations.same_batch_waits.is_empty());
    }
    #[test]
    fn pna_input_stops_cascade_retains_text_and_clones_independently() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        vm.set_pna_input_enabled(true);
        let mut scene = input_scene();
        assert!(scene
            .insert_layer(vec![3], scene.layers[&vec![1]].clone())
            .is_ok());
        vm.register_animation_wait(AnimationKey {
            layer: vec![1],
            animation: vec![2],
            context: -1,
        });
        vm.register_pna_wait(vec![7], vec![8], true);
        vm.register_animation_wait(AnimationKey {
            layer: vec![3],
            animation: vec![2],
            context: -1,
        });
        vm.end_animation_dispatch_batch();
        let displayed = crate::TextWait {
            id: 0,
            from: 0,
            next_pc: 0,
        };
        vm.pending_text = Some(displayed);
        vm.next_text_id = 1;
        vm.text_input_order.insert(0, vm.next_input_order);
        vm.next_input_order += 1;
        let mut saved = vm.clone();
        let mut saved_scene = scene.clone();
        for (timeline, scene) in [(&mut vm, &mut scene), (&mut saved, &mut saved_scene)] {
            let mut host = PageHost::default();
            assert!(timeline.text_input_changes_waits(displayed));
            let crate::TextAdvance::Retained { wait } = timeline
                .advance_text_with_animations(scene, displayed, &mut host)
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(host.0, 0);
            assert_eq!(wait.id, 1);
            assert_eq!(timeline.text_input_order.get(&wait.id), Some(&3));
            assert!(!timeline.has_pending_pna_wait());
            assert_eq!(timeline.animation_input_generation(), 1);
            assert_eq!(
                timeline
                    .advance_text_with_animations(scene, displayed, &mut host)
                    .unwrap(),
                crate::TextAdvance::Ignored
            );
            timeline.advance_animations(scene, 16, 16, -1);
            assert_eq!(scene.layers[&vec![1]].payload.vectors[0][0], 100.0);
            assert_eq!(scene.layers[&vec![3]].payload.vectors[0][0], 1.6);
            assert!(timeline.text_input_changes_waits(wait));
        }
    }

    #[test]
    fn pna_and_timer_consumers_keep_creation_order_including_equal_order() {
        let bytes = timer_input_program();
        let program = NativeProgram::decode(&bytes, 3).unwrap();
        for timer_first in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_timer_input_enabled(true);
            vm.set_pna_input_enabled(true);
            if timer_first {
                register_input_timer_for_test(&mut vm);
            }
            vm.register_pna_wait(vec![7], vec![8], true);
            if !timer_first {
                register_input_timer_for_test(&mut vm);
            }
            let timer_token = vm.timers.waiting.front().unwrap().input_token;
            let pna_token = 1u64 << 61;
            assert_eq!(
                vm.pending_animation_input(),
                Some(if timer_first { timer_token } else { pna_token })
            );
            let mut scene = input_scene();
            let first = vm.pending_animation_input().unwrap();
            assert!(vm.interrupt_animation_waits(&mut scene, first).unwrap());
            assert_eq!(vm.has_pending_pna_wait(), timer_first);
            assert_eq!(vm.has_pending_timer_wait(), !timer_first);
            assert_eq!(
                vm.pending_animation_input(),
                Some(if timer_first { pna_token } else { timer_token })
            );
            assert!(!vm.interrupt_animation_waits(&mut scene, first).unwrap());
            let second = vm.pending_animation_input().unwrap();
            assert!(vm.interrupt_animation_waits(&mut scene, second).unwrap());
            assert!(!vm.has_pending_pna_wait());
            assert!(!vm.has_pending_timer_wait());
            assert_eq!(vm.animation_input_generation(), 2);
        }
    }

    #[test]
    fn pna_capability_preserves_legacy_animation_identities_and_duplicate_fifo() {
        let program = NativeProgram::decode(&[], 1).unwrap();
        for enabled in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            vm.set_pna_input_enabled(enabled);
            vm.register_pna_wait(vec![7], vec![8], true);
            vm.register_pna_wait(vec![7], vec![8], true);
            let first = 1u64 << 61;
            assert_eq!(vm.pending_animation_input(), enabled.then_some(first));
            assert_eq!(vm.next_input_order, if enabled { 2 } else { 0 });
            if enabled {
                let mut scene = input_scene();
                let mut saved = vm.clone();
                assert!(vm.interrupt_animation_waits(&mut scene, first).unwrap());
                assert_eq!(vm.pna_session.waiting.len(), 1);
                assert_eq!(saved.pna_session.waiting.len(), 2);
                assert_eq!(vm.pending_animation_input(), Some(first | 1));
                assert!(!vm.interrupt_animation_waits(&mut scene, first).unwrap());
                assert!(saved.interrupt_animation_waits(&mut scene, first).unwrap());
                assert_eq!(
                    saved.pending_animation_input(),
                    vm.pending_animation_input()
                );
            } else {
                vm.register_animation_wait(AnimationKey {
                    layer: vec![1],
                    animation: vec![2],
                    context: -1,
                });
                assert_eq!(vm.pending_animation_input(), Some(0));
                assert_eq!(vm.next_input_order, 1);
            }
        }
    }
}

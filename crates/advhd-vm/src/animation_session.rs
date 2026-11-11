use crate::{
    AnimationCurve, NativeScriptVm, PositionAnimationError, SceneState, ScriptStepOutcome,
    SessionError, StandardGraphic, StepOutcome,
};
use advhd_script::native_animation::{AnimationParameters, AnimationWaitParameters};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnimationKey {
    layer: Vec<u16>,
    animation: Vec<u16>,
    context: i32,
}

#[derive(Default, Clone)]
pub(crate) struct AnimationSession {
    pub(crate) waiting: Option<Vec<AnimationKey>>,
    same_batch_waits: Vec<AnimationKey>,
    events: VecDeque<AnimationKey>,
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
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
            || self.pna_session.waiting.is_some()
        {
            return self.step(|_| None).map_err(AnimationError::Session);
        }
        let from = self.control.pc;
        let opcode = self.location().opcode;
        if !matches!(opcode, Some(0x47 | 0x48 | 0x57)) {
            return Err(AnimationError::NotAnimation { pc: from });
        }
        let instruction = self.control.program.instructions[self
            .control
            .program
            .index(from)
            .map_err(|e| AnimationError::Session(SessionError::Control(e)))?];
        if opcode == Some(0x57) {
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
            if p.group > 3 || !matches!(p.repeat, -1 | 0) {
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
            if p.flag != 0
                || !p.callback.is_empty()
                || !matches!(p.wait_mode, 0 | 2 | 3)
                || p.repeat_override < 0
            {
                return Err(AnimationError::UnsupportedParameters { pc: from });
            }
            let layer_name = resolve_name(p.layer_name).map_err(AnimationError::Host)?;
            let animation = resolve_name(p.animation_name).map_err(AnimationError::Host)?;
            if let Some(layer) = scene.layers.get_mut(&layer_name) {
                if layer.payload.animations.is_looping(&animation)
                    && (p.wait_mode != 0 || p.repeat_override != 0)
                {
                    return Err(AnimationError::UnsupportedParameters { pc: from });
                }
                layer
                    .payload
                    .animations
                    .check_start_with_replays(&animation, p.repeat_override as u16)
                    .map_err(|error| AnimationError::Bank { pc: from, error })?;
                if p.wait_mode != 0 {
                    prepare_wait().map_err(AnimationError::Host)?;
                }
                layer
                    .payload
                    .animations
                    .start(&animation, p.repeat_override as u16)
                    .map_err(|error| AnimationError::Bank { pc: from, error })?;
                if p.wait_mode != 0 {
                    self.animations.same_batch_waits.push(AnimationKey {
                        layer: layer_name,
                        animation,
                        context: -1,
                    });
                    let batch_end = p.wait_mode == 2;
                    if batch_end {
                        self.end_animation_dispatch_batch();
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

    /// Seal waits registered by mode 3. Call whenever the host ends a script
    /// dispatch batch, before attempting the next batch. Mode 2 seals its own
    /// batch; repeated calls without new registrations have no effect.
    pub fn end_animation_dispatch_batch(&mut self) {
        if !self.animations.same_batch_waits.is_empty() {
            self.animations.waiting = Some(std::mem::take(&mut self.animations.same_batch_waits));
        }
    }

    /// Whether the current batch boundary is blocked by animation waits.
    pub fn has_pending_animation_wait(&self) -> bool {
        self.animations.waiting.is_some()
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
        for name in &scene.order {
            let graphic = &mut scene.layers.get_mut(name).unwrap().payload;
            for animation in graphic.animations.advance_layer(
                &mut graphic.vectors,
                &mut graphic.color[3],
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
            let waits = self
                .animations
                .waiting
                .as_mut()
                .unwrap_or(&mut self.animations.same_batch_waits);
            if let Some(index) = waits.iter().position(|key| key == event) {
                waits.remove(index);
                if waits.is_empty() {
                    self.animations.waiting = None;
                }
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
}

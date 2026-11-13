use crate::{
    NamedStringError, NativeScriptVm, SceneState, ScriptStepOutcome, SessionError, StepOutcome,
    StringLimits, StringMode,
};
use advhd_script::native_layer_order::LayerOrderParameters;
use std::collections::BTreeSet;
#[derive(Debug)]
pub enum LayerOrderError<E> {
    Session(SessionError),
    Host(E),
    Name(NamedStringError),
    NotLayerOrder { pc: usize },
    UnsupportedPattern { pc: usize, index: usize },
}
impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Native case-sensitive regex-search behavior for ASCII literal patterns.
    /// Regex metacharacters and non-ASCII patterns remain explicit errors.
    pub fn step_layer_order<L, S, E>(
        &mut self,
        scene: &mut SceneState<L, S>,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, E>,
        limits: StringLimits,
    ) -> Result<ScriptStepOutcome, LayerOrderError<E>> {
        self.validate_callback_instruction()
            .map_err(LayerOrderError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(LayerOrderError::Session);
        }
        let pc = self.control.pc;
        if self.location().opcode != Some(0x3f) {
            return Err(LayerOrderError::NotLayerOrder { pc });
        }
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| LayerOrderError::Session(SessionError::Control(e)))?;
        let i = self.control.program.instructions[index];
        let p = LayerOrderParameters::parse(i.operands).expect("validated 3F layout");
        let mut patterns = Vec::with_capacity(p.patterns.len());
        for bytes in p.patterns {
            let decoded = decode(bytes).map_err(LayerOrderError::Host)?;
            patterns.push(
                self.named_strings
                    .resolve(&decoded, StringMode::Expanded, limits)
                    .map_err(LayerOrderError::Name)?,
            );
        }
        if scene.layers.len() >= 2 {
            for (index, pattern) in patterns.iter().enumerate() {
                if pattern
                    .iter()
                    .any(|&c| c > 127 || b".\\^$*+?()[]{}|".contains(&(c as u8)))
                {
                    return Err(LayerOrderError::UnsupportedPattern { pc, index });
                }
            }
            let mut order = Vec::with_capacity(scene.order.len());
            let mut selected = BTreeSet::new();
            for pattern in patterns {
                for name in scene.layers.keys().rev() {
                    if !selected.contains(name)
                        && (pattern.is_empty()
                            || name.windows(pattern.len()).any(|part| part == pattern))
                    {
                        selected.insert(name.clone());
                        order.push(name.clone());
                    }
                }
            }
            order.extend(
                scene
                    .order
                    .iter()
                    .filter(|name| !selected.contains(*name))
                    .cloned(),
            );
            scene.order = order;
            // Native 497AC0 changes list links, not scene +0C dirty flag.
        }
        self.control.pc = i.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: i.next_pc,
            opcode: 0x3f,
        }))
    }
}

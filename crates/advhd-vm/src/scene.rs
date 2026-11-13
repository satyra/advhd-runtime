//! Owned scene subset for the candidate 1.9.9.10 profile.
//! Backend resources belong to layer payloads and are released by their Drop.
use std::collections::BTreeMap;

use crate::{
    clear_layer_cancels_event, NativeScriptVm, ScriptStepOutcome, SessionError, StepOutcome,
};

#[derive(Clone)]
pub struct SceneLayer<T> {
    /// Native object +0x168; its higher-level meaning is not yet established.
    pub associated_name: Vec<u16>,
    pub payload: T,
}

#[derive(Clone)]
pub struct NamedSceneEvent<T> {
    pub kind: u32,
    pub name: Vec<u16>,
    pub payload: T,
}

/// The host supplies the actual scene; the VM never invents an empty one.
/// Names are decoded UTF-16 without a terminating NUL.
/// Clone copies scene structure; payload cloning follows L/E's contracts. A
/// checkpoint adapter must use immutable shared resources or independent owned
/// payloads, not shared mutable device state.
#[derive(Clone)]
pub struct SceneState<L, E> {
    pub(crate) layers: BTreeMap<Vec<u16>, SceneLayer<L>>,
    pub(crate) order: Vec<Vec<u16>>,
    pub(crate) effects: Vec<crate::LayerEffect>,
    pub(crate) camera_vectors: [[f32; 3]; 3],
    pub(crate) camera_animations: crate::PositionAnimationBank,
    events: Vec<NamedSceneEvent<E>>,
    pub(crate) dirty: bool,
}

impl<L, E> Default for SceneState<L, E> {
    fn default() -> Self {
        Self {
            layers: BTreeMap::new(),
            order: Vec::new(),
            effects: Vec::new(),
            camera_vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
            camera_animations: Default::default(),
            events: Vec::new(),
            dirty: false,
        }
    }
}

impl<L, E> SceneState<L, E> {
    /// Duplicate names are rejected without replacing/releasing the old layer.
    pub fn insert_layer(
        &mut self,
        name: Vec<u16>,
        layer: SceneLayer<L>,
    ) -> Result<(), SceneLayer<L>> {
        match self.layers.entry(name.clone()) {
            std::collections::btree_map::Entry::Occupied(_) => Err(layer),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(layer);
                self.order.push(name);
                self.dirty = true;
                Ok(())
            }
        }
    }

    pub fn layer(&self, name: &[u16]) -> Option<&SceneLayer<L>> {
        self.layers.get(name)
    }
    pub fn layer_order(&self) -> &[Vec<u16>] {
        &self.order
    }
    pub fn effects(&self) -> &[crate::LayerEffect] {
        &self.effects
    }
    pub fn camera_scale(&self) -> [f32; 2] {
        [self.camera_vectors[2][0], self.camera_vectors[2][1]]
    }

    pub fn camera_animation_running(&self) -> bool {
        self.camera_animations.is_running()
    }
    pub fn events(&self) -> &[NamedSceneEvent<E>] {
        &self.events
    }
    pub fn push_event(&mut self, event: NamedSceneEvent<E>) {
        self.events.push(event);
    }
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    fn remove_layer(&mut self, name: &[u16]) {
        if let Some(layer) = self.layers.remove(name) {
            self.order.retain(|item| item != name);
            drop(layer);
            self.dirty = true;
        }
    }

    /// Shared verified 4984A0 selection and following 520F50 event phase.
    /// This does not add opcode 37's separate associated-object traversal.
    pub(crate) fn clear_primary_layers_and_events(
        &mut self,
        selector: &[u16],
        pc: usize,
    ) -> Result<(), SessionError> {
        if selector == [42] {
            self.clear_all_layers();
            return Ok(());
        }
        if selector
            .iter()
            .any(|&unit| unit > 127 || b".\\^$*+?()[]{}|".contains(&(unit as u8)))
            || self
                .layers
                .values()
                .any(|layer| !layer.associated_name.is_empty())
        {
            return Err(SessionError::UnsupportedLayerSelector { pc });
        }
        let names: Vec<_> = self
            .layers
            .keys()
            .filter(|name| {
                selector.is_empty() || name.windows(selector.len()).any(|part| part == selector)
            })
            .cloned()
            .collect();
        for name in names {
            self.remove_layer(&name);
        }
        self.cancel_layer_events(selector);
        Ok(())
    }

    /// One scan of remaining objects, mirroring 0x498180. This is deliberately
    /// not recursive. Returned names are for the caller's subsequent event pass.
    pub fn remove_associated_layers(&mut self, selector: &[u16]) -> Vec<Vec<u16>> {
        let names: Vec<_> = self
            .layers
            .iter()
            .filter(|(_, layer)| layer.associated_name == selector)
            .map(|(name, _)| name.clone())
            .collect();
        for name in &names {
            self.remove_layer(name);
        }
        names
    }

    pub fn cancel_layer_events(&mut self, selector: &[u16]) {
        self.events
            .retain(|event| !clear_layer_cancels_event(event.kind, &event.name, selector));
    }

    /// Opcode 37's verified wildcard branch. Captured transition images are
    /// owned separately by the renderer and must not be attached as layers.
    pub fn clear_all_layers(&mut self) {
        while let Some((name, layer)) = self.layers.pop_first() {
            self.order.retain(|item| item != &name);
            drop(layer);
        }
        self.dirty = true;
        self.cancel_layer_events(&[42]);
        // The native associated-layer pass now sees an empty layer map.
    }
}

impl<P, E> SceneState<crate::StandardGraphic<P>, E> {
    /// Animation clocks are independent of a pending text input wait.
    pub fn animation_running(&self) -> bool {
        self.camera_animation_running()
            || self.layers.values().any(|layer| {
                let graphic = &layer.payload;
                graphic.animations.is_running()
                    || (graphic.enabled
                        && graphic
                            .pna
                            .as_ref()
                            .is_some_and(crate::PnaAnimationBank::is_running))
            })
    }
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    /// Execute with an explicitly supplied scene. Non-scene instructions retain
    /// the usual pending-window/capture and call-resolution behavior.
    /// Payloads must own their backend resources; metadata-only payloads only
    /// provide a headless state test, not graphics execution.
    pub fn step_with_scene<L, E>(
        &mut self,
        scene: &mut SceneState<L, E>,
        resolve: impl FnMut(&[u8]) -> Option<&'program crate::NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, SessionError> {
        self.validate_callback_instruction()?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(resolve);
        }
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(SessionError::Control)?;
        let Some(instruction) = self.control.program.instructions.get(index) else {
            return self.step(resolve);
        };
        if instruction.opcode == 0x3f {
            if scene.layers.len() >= 2 {
                return Err(SessionError::UnsupportedLayerOrder {
                    pc,
                    layers: scene.layers.len(),
                });
            }
            self.control.pc = instruction.next_pc;
            return Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: pc,
                to: instruction.next_pc,
                opcode: 0x3f,
            }));
        }
        if instruction.opcode != 0x37 {
            return self.step(resolve);
        }
        let next = instruction.next_pc;
        let selector: Vec<u16> = instruction.operands[..instruction.operands.len() - 1]
            .iter()
            .map(|&unit| u16::from(unit))
            .collect();
        scene.clear_primary_layers_and_events(&selector, pc)?;
        self.cancel_layer_registrations(&selector);
        self.control.pc = next;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: next,
            opcode: 0x37,
        }))
    }
}

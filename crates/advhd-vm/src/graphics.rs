//! Standard-layer (native type 4) creation subset. Other native layer types and
//! the native external attachment manager are not modeled by this scene type.
use crate::{
    NativeProgram, NativeScriptVm, SceneLayer, SceneState, ScriptStepOutcome, SessionError,
    StepOutcome,
};
use advhd_script::native_graphics::GraphicsLoadParameters;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicIdentity {
    pub archive: Vec<u16>,
    pub resource: Vec<u16>,
}

pub struct ResolvedGraphic {
    pub layer_name: Vec<u16>,
    pub identity: GraphicIdentity,
}

pub struct StandardGraphic<P> {
    pub identity: GraphicIdentity,
    /// Native +4; controls the draw-enabled branch.
    pub enabled: bool,
    /// Native +70. Preserve the byte until the rendering mode is fully mapped.
    pub option: u8,
    /// Native +164; preserved with associated_name on replacement.
    pub association_mode: u32,
    /// Native vectors at +08, +14, +20 (position/rotation/scale candidates).
    pub vectors: [[f32; 3]; 3],
    pub payload: P,
    pub animations: crate::PositionAnimationBank,
}

/// The host implements actual name conversion/configuration, resource loading,
/// and backend initialization. Returning success requires initialized resources;
/// a metadata-only host is only suitable for state tests.
pub trait GraphicsHost {
    type Payload;
    type Error;
    fn decode_layer_name(&mut self, name: &[u8]) -> Result<Vec<u16>, Self::Error>;
    fn resolve(
        &mut self,
        parameters: GraphicsLoadParameters<'_>,
    ) -> Result<ResolvedGraphic, Self::Error>;
    fn create_standard(
        &mut self,
        identity: &GraphicIdentity,
        enabled: bool,
        option: u8,
    ) -> Result<Self::Payload, Self::Error>;
    /// Query `<resource file stem>.mos` in the same archive. Must distinguish
    /// absence from an I/O or archive error. No resource-name routing fallback.
    fn has_mos(&mut self, identity: &GraphicIdentity) -> Result<bool, Self::Error>;
    fn notify_mos(&mut self, present: bool);
}

#[derive(Debug, Clone, Copy)]
pub struct GraphicsHostState {
    /// Native scene +20, not whether a capture request is currently pending.
    pub capture_object_present: bool,
    /// Native engine +1A28 enables notification number 7.
    pub notification_enabled: bool,
}

#[derive(Debug)]
pub enum GraphicsStepError<E> {
    Session(SessionError),
    Host(E),
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn step_with_graphics<H: GraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        state: GraphicsHostState,
        resolve_script: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        if self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition.waiting
            || self.timers.waiting.is_some()
            || self.animations.waiting.is_some()
        {
            return self
                .step_with_scene(scene, resolve_script)
                .map_err(GraphicsStepError::Session);
        }
        if self.location().opcode == Some(0x45) {
            return self.get_graphic_vector(scene, host);
        }
        if self.location().opcode == Some(0x46) {
            return self.set_graphic_vector(scene, host);
        }
        if self.location().opcode != Some(0x33) {
            return self
                .step_with_scene(scene, resolve_script)
                .map_err(GraphicsStepError::Session);
        }
        let from = self.control.pc;
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        let parameters = GraphicsLoadParameters::parse(instruction.operands)
            .expect("profile decoder validated opcode 33 operands");
        let resolved = host.resolve(parameters).map_err(GraphicsStepError::Host)?;
        let reuse = scene
            .layers
            .get(&resolved.layer_name)
            .is_some_and(|old| old.payload.identity == resolved.identity);
        // Build before touching the old object. A failed resource load leaves
        // scene state, events, PC, and the existing resource owners intact.
        let replacement = if reuse {
            None
        } else {
            Some(
                host.create_standard(
                    &resolved.identity,
                    parameters.option_flag,
                    parameters.option_value,
                )
                .map_err(GraphicsStepError::Host)?,
            )
        };
        // Query the proposed scene before committing: read failures cannot leave
        // a half-committed instruction. The host must use a stable resource view.
        let mut has_mos = false;
        for (name, layer) in &scene.layers {
            let identity = if name == &resolved.layer_name {
                &resolved.identity
            } else {
                &layer.payload.identity
            };
            if host.has_mos(identity).map_err(GraphicsStepError::Host)? {
                has_mos = true;
                break;
            }
        }
        if !has_mos && !scene.layers.contains_key(&resolved.layer_name) {
            has_mos = host
                .has_mos(&resolved.identity)
                .map_err(GraphicsStepError::Host)?;
        }
        if let Some(payload) = replacement {
            let (associated_name, association_mode) = scene
                .layers
                .get(&resolved.layer_name)
                .map(|old| (old.associated_name.clone(), old.payload.association_mode))
                .unwrap_or_default();
            let layer = SceneLayer {
                associated_name,
                payload: StandardGraphic {
                    identity: resolved.identity,
                    enabled: parameters.option_flag,
                    option: parameters.option_value,
                    association_mode,
                    vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                    animations: Default::default(),
                    payload,
                },
            };
            let old = scene.layers.insert(resolved.layer_name.clone(), layer);
            if old.is_none() {
                scene.order.push(resolved.layer_name.clone());
            }
            drop(old);
            scene.dirty = true;
            scene.cancel_layer_events(&resolved.layer_name);
        } else {
            scene
                .layers
                .get_mut(&resolved.layer_name)
                .unwrap()
                .payload
                .option = parameters.option_value;
        }
        if state.notification_enabled && (!state.capture_object_present || has_mos) {
            host.notify_mos(has_mos);
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x33,
        }))
    }

    /// 0x45 validates all four float-encoded destination indices first. For
    /// properties 0..2 only three variables are written, in operand order.
    fn get_graphic_vector<H: GraphicsHost, E>(
        &mut self,
        scene: &SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        let from = self.control.pc;
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        let name_end = instruction.operands.iter().position(|&b| b == 0).unwrap();
        let name = host
            .decode_layer_name(&instruction.operands[..name_end])
            .map_err(GraphicsStepError::Host)?;
        let args = &instruction.operands[name_end + 1..];
        let property = u16::from_le_bytes(args[..2].try_into().unwrap());
        let mut destinations = [0; 4];
        for (i, destination) in destinations.iter_mut().enumerate() {
            let value = f32::from_le_bytes(args[2 + i * 4..6 + i * 4].try_into().unwrap());
            *destination = self
                .control
                .float_number_index(value)
                .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        }
        if let Some(layer) = scene.layers.get(&name) {
            if property > 2 {
                return Err(GraphicsStepError::Session(
                    SessionError::UnsupportedLayerProperty { pc: from, property },
                ));
            }
            for (&destination, &value) in destinations[..3]
                .iter()
                .zip(&layer.payload.vectors[usize::from(property)])
            {
                self.control.numbers[destination] = value;
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x45,
        }))
    }

    fn set_graphic_vector<H: GraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        let from = self.control.pc;
        let index = self
            .control
            .program
            .index(from)
            .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        let name_end = instruction.operands.iter().position(|&b| b == 0).unwrap();
        let name = host
            .decode_layer_name(&instruction.operands[..name_end])
            .map_err(GraphicsStepError::Host)?;
        let args = &instruction.operands[name_end + 1..];
        let property = u16::from_le_bytes(args[..2].try_into().unwrap());
        let mut values = [0.0; 4];
        for (i, value) in values.iter_mut().enumerate() {
            *value = f32::from_le_bytes(args[3 + i * 4..7 + i * 4].try_into().unwrap());
            if args[2] & (0x80 >> i) != 0 {
                *value = self
                    .control
                    .indirect_number(*value)
                    .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
            }
        }
        if let Some(layer) = scene.layers.get_mut(&name) {
            if property > 2 {
                return Err(GraphicsStepError::Session(
                    SessionError::UnsupportedLayerProperty { pc: from, property },
                ));
            }
            layer.payload.vectors[usize::from(property)].copy_from_slice(&values[..3]);
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x46,
        }))
    }
}

//! Native type 4 standard and type 2 PNA layer creation.
//! The external attachment manager is not modeled by this scene type.
use crate::{
    NativeProgram, NativeScriptVm, SceneLayer, SceneState, ScriptStepOutcome, SessionError,
    StepOutcome,
};
use advhd_script::native_graphics::{GraphicsLoadParameters, LayerMaskParameters};
use advhd_script::native_movie::{MovieLoadParameters, MovieStartParameters};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicIdentity {
    pub archive: Vec<u16>,
    pub resource: Vec<u16>,
}

pub struct ResolvedGraphic {
    pub layer_name: Vec<u16>,
    pub identity: GraphicIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicKind {
    Standard,
    Pna,
    Movie,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerEffect {
    Monochrome,
    Inverse,
    BlurHorizontal,
    BlurVertical,
    BloomHorizontal,
    BloomVertical,
    BloomSquare,
    ColorCombine,
    PositionMap,
}

/// Common layer state; payload owns the kind-specific image resources.
#[derive(Clone)]
pub struct StandardGraphic<P> {
    pub kind: GraphicKind,
    /// Present exactly for kind Pna; retained on reuse, reset on replacement.
    pub pna: Option<crate::PnaAnimationBank>,
    pub identity: GraphicIdentity,
    /// Native +4; controls the draw-enabled branch.
    pub enabled: bool,
    /// Native +70. Preserve the byte until the rendering mode is fully mapped.
    pub option: u8,
    /// Native +164; preserved with associated_name on replacement.
    pub association_mode: u32,
    /// Native vectors at +08, +14, +20 (position/rotation/scale candidates).
    pub vectors: [[f32; 3]; 3],
    /// Native RGBA at +38, exposed as property 6.
    pub color: [f32; 4],
    /// Native source rectangle at +48, in source pixels.
    pub source_rect: Option<[f32; 4]>,
    pub effects: Vec<LayerEffect>,
    pub payload: P,
    pub secondary_mask: Option<P>,
    pub secondary_mask_offset: [f32; 2],
    pub animations: crate::PositionAnimationBank,
}

impl<P> StandardGraphic<P> {
    fn new(
        kind: GraphicKind,
        identity: GraphicIdentity,
        enabled: bool,
        option: u8,
        payload: P,
    ) -> Self {
        Self {
            kind,
            pna: (kind == GraphicKind::Pna).then(crate::PnaAnimationBank::default),
            identity,
            enabled,
            option,
            association_mode: 0,
            vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
            color: [1.0; 4],
            effects: Vec::new(),
            payload,
            secondary_mask: None,
            secondary_mask_offset: [0.0; 2],
            source_rect: None,
            animations: Default::default(),
        }
    }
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
        layer_name: &[u16],
        resource_name: &[u16],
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

/// Type-2 resource initialization, separate from the type-4 PNG loader.
pub trait PnaGraphicsHost: GraphicsHost {
    fn resolve_pna(
        &mut self,
        layer_name: &[u16],
        resource: &[u16],
    ) -> Result<GraphicIdentity, Self::Error>;
    fn create_pna(
        &mut self,
        identity: &GraphicIdentity,
        enabled: bool,
        option: u8,
    ) -> Result<Self::Payload, Self::Error>;
}

/// Replace the visible PNA leaf set after all requested assets are prepared.
pub trait PnaCharacterHost: PnaGraphicsHost {
    fn prepare_character_parts(
        &mut self,
        identity: &GraphicIdentity,
        payload: &Self::Payload,
        indices: &[i16],
    ) -> Result<Self::Payload, Self::Error>;
}

struct GraphicRequest {
    resolved: ResolvedGraphic,
    kind: GraphicKind,
    enabled: bool,
    option: u8,
    next_pc: usize,
    opcode: u8,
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
    Name(crate::NamedStringError),
    InvalidLayerMask { pc: usize },
    UnsupportedLayerMask { pc: usize, slot: u8 },
    MissingLayerMaskTarget { pc: usize, name: Vec<u16> },
    UnsupportedLayerDrawOption { pc: usize, value_bits: u32 },
    UnsupportedLayerEffect { pc: usize, id: i16 },
    UnsupportedSceneEffect { pc: usize, id: i16 },
    UnsupportedCharacterParts { pc: usize, mode: u8, visible: u8 },
    UnsupportedMovie { pc: usize },
}

impl<'program, 'bytes> NativeScriptVm<'program, 'bytes> {
    pub fn step_with_graphics<H: GraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        state: GraphicsHostState,
        limits: crate::StringLimits,
        resolve_script: impl FnMut(&[u8]) -> Option<&'program NativeProgram<'bytes>>,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self
                .step_with_scene(scene, resolve_script)
                .map_err(GraphicsStepError::Session);
        }
        if matches!(self.location().opcode, Some(0x42 | 0x43)) {
            return self.step_layer_effect(scene, host, limits);
        }
        if matches!(self.location().opcode, Some(0x3d | 0x3e)) {
            let pc = self.control.pc;
            let index = self
                .control
                .program
                .index(pc)
                .map_err(|error| GraphicsStepError::Session(SessionError::Control(error)))?;
            let instruction = self.control.program.instructions[index];
            if instruction.opcode == 0x3e {
                scene.effects.clear();
            } else {
                let id = i16::from_le_bytes(instruction.operands.try_into().unwrap());
                let effect = match id {
                    0 => LayerEffect::Monochrome,
                    1 => LayerEffect::Inverse,
                    2 => LayerEffect::BlurHorizontal,
                    3 => LayerEffect::BlurVertical,
                    11 => LayerEffect::ColorCombine,
                    _ => return Err(GraphicsStepError::UnsupportedSceneEffect { pc, id }),
                };
                scene.effects.push(effect);
            }
            self.control.pc = instruction.next_pc;
            return Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: pc,
                to: instruction.next_pc,
                opcode: instruction.opcode,
            }));
        }
        if self.location().opcode == Some(0x45) {
            return self.get_graphic_vector(scene, host, limits);
        }
        if self.location().opcode == Some(0x46) {
            return self.set_graphic_vector(scene, host, limits);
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
        let layer = host
            .decode_layer_name(parameters.layer_name)
            .map_err(GraphicsStepError::Host)?;
        let resource = host
            .decode_layer_name(parameters.resource_name)
            .map_err(GraphicsStepError::Host)?;
        let layer = self
            .named_strings
            .resolve(&layer, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
        let resource = self
            .named_strings
            .resolve(&resource, crate::StringMode::Resource, limits)
            .map_err(GraphicsStepError::Name)?;
        // Archive selection must see the expanded field-10 resource, not its key.
        let resolved = host
            .resolve(&layer, &resource)
            .map_err(GraphicsStepError::Host)?;
        self.apply_graphic(
            scene,
            host,
            state,
            GraphicRequest {
                resolved,
                kind: GraphicKind::Standard,
                enabled: parameters.option_flag,
                option: parameters.option_value,
                next_pc: instruction.next_pc,
                opcode: 0x33,
            },
            H::create_standard,
        )
    }

    /// Create the original movie layer only after the host has opened its media.
    pub fn step_movie_load<P, E, H>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, E>,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, H>,
        prepare: impl FnOnce(&[u16], bool) -> Result<P, H>,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|error| GraphicsStepError::Session(SessionError::Control(error)))?;
        let instruction = self.control.program.instructions[index];
        if instruction.opcode != 0x35 {
            return Err(GraphicsStepError::UnsupportedMovie { pc });
        }
        let p = MovieLoadParameters::parse(instruction.operands)
            .map_err(|_| GraphicsStepError::UnsupportedMovie { pc })?;
        if p.draw_option != 1 || p.enabled != 1 || p.audio != 1 {
            return Err(GraphicsStepError::UnsupportedMovie { pc });
        }
        let layer = decode(p.layer).map_err(GraphicsStepError::Host)?;
        let resource = decode(p.resource).map_err(GraphicsStepError::Host)?;
        if scene.layer(&layer).is_some() {
            return Err(GraphicsStepError::UnsupportedMovie { pc });
        }
        let payload = prepare(&resource, p.audio != 0).map_err(GraphicsStepError::Host)?;
        let identity = GraphicIdentity {
            archive: Vec::new(),
            resource,
        };
        let graphic = StandardGraphic::new(
            GraphicKind::Movie,
            identity,
            p.enabled != 0,
            p.draw_option,
            payload,
        );
        if scene
            .insert_layer(
                layer.clone(),
                SceneLayer {
                    associated_name: Vec::new(),
                    payload: graphic,
                },
            )
            .is_err()
        {
            unreachable!("movie layer checked before creation");
        }
        scene.cancel_layer_events(&layer);
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: 0x35,
        }))
    }

    /// Verified natural completion path. The host waits for its media backend;
    /// on cancellation the play instruction remains at its original PC.
    pub fn step_movie_play<P, E, H>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, E>,
        decode: impl FnOnce(&[u8]) -> Result<Vec<u16>, H>,
        play: impl FnOnce(&mut P, u8) -> Result<bool, H>,
    ) -> Result<bool, GraphicsStepError<H>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|error| GraphicsStepError::Session(SessionError::Control(error)))?;
        let instruction = self.control.program.instructions[index];
        if instruction.opcode != 0x3a {
            return Err(GraphicsStepError::UnsupportedMovie { pc });
        }
        let p = MovieStartParameters::parse(instruction.operands)
            .map_err(|_| GraphicsStepError::UnsupportedMovie { pc })?;
        if p.position_mode != 0 || !matches!(p.wait_mode, 1 | 2) {
            return Err(GraphicsStepError::UnsupportedMovie { pc });
        }
        let name = decode(p.layer).map_err(GraphicsStepError::Host)?;
        let layer = scene
            .layers
            .get_mut(&name)
            .filter(|layer| layer.payload.kind == GraphicKind::Movie)
            .ok_or(GraphicsStepError::UnsupportedMovie { pc })?;
        if !play(&mut layer.payload.payload, p.wait_mode).map_err(GraphicsStepError::Host)? {
            return Ok(false);
        }
        self.control.pc = instruction.next_pc;
        Ok(true)
    }

    pub fn step_layer_mask<P, E, H>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<P>, E>,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u16>, H>,
        mut load: impl FnMut(&[u16], &[u16]) -> Result<P, H>,
        limits: crate::StringLimits,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
            || self.shake_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(GraphicsStepError::Session);
        }
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|error| GraphicsStepError::Session(SessionError::Control(error)))?;
        let instruction = self.control.program.instructions[index];
        if instruction.opcode != 0x40 {
            return Err(GraphicsStepError::InvalidLayerMask { pc });
        }
        let p = LayerMaskParameters::parse(instruction.operands)
            .map_err(|_| GraphicsStepError::InvalidLayerMask { pc })?;
        if p.slot != 0 {
            return Err(GraphicsStepError::UnsupportedLayerMask { pc, slot: p.slot });
        }
        let mut resolve = |bytes| {
            let name = decode(bytes).map_err(GraphicsStepError::Host)?;
            self.named_strings
                .resolve(&name, crate::StringMode::Expanded, limits)
                .map_err(GraphicsStepError::Name)
        };
        let layer = resolve(p.layer)?;
        let resource = resolve(p.resource)?;
        let graphic = scene.layers.get_mut(&layer).ok_or_else(|| {
            GraphicsStepError::MissingLayerMaskTarget {
                pc,
                name: layer.clone(),
            }
        })?;
        graphic.payload.secondary_mask =
            Some(load(&layer, &resource).map_err(GraphicsStepError::Host)?);
        graphic.payload.secondary_mask_offset = [0.0; 2];
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: 0x40,
        }))
    }

    pub fn step_pna_graphics<H: PnaGraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        state: GraphicsHostState,
        limits: crate::StringLimits,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
            || self.location().opcode != Some(0x34)
        {
            return self.step_with_graphics(scene, host, state, limits, |_| None);
        }
        let index = self
            .control
            .program
            .index(self.control.pc)
            .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        let p = GraphicsLoadParameters::parse(instruction.operands)
            .expect("profile decoder validated opcode 34 operands");
        let layer = host
            .decode_layer_name(p.layer_name)
            .map_err(GraphicsStepError::Host)?;
        let resource = host
            .decode_layer_name(p.resource_name)
            .map_err(GraphicsStepError::Host)?;
        let layer_name = self
            .named_strings
            .resolve(&layer, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
        let resource = self
            .named_strings
            .resolve(&resource, crate::StringMode::Resource, limits)
            .map_err(GraphicsStepError::Name)?;
        let identity = host
            .resolve_pna(&layer_name, &resource)
            .map_err(GraphicsStepError::Host)?;
        self.apply_graphic(
            scene,
            host,
            state,
            GraphicRequest {
                resolved: ResolvedGraphic {
                    layer_name,
                    identity,
                },
                kind: GraphicKind::Pna,
                enabled: p.option_flag,
                option: p.option_value,
                next_pc: instruction.next_pc,
                opcode: 0x34,
            },
            H::create_pna,
        )
    }

    pub fn step_character_parts<H: PnaCharacterHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        state: GraphicsHostState,
        limits: crate::StringLimits,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        self.validate_callback_instruction()
            .map_err(GraphicsStepError::Session)?;
        use advhd_script::native_graphics::CharacterPartParameters;
        if self.parallel_wait_pending() || self.location().opcode != Some(0x39) {
            return self.step_with_graphics(scene, host, state, limits, |_| None);
        }
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|error| GraphicsStepError::Session(SessionError::Control(error)))?;
        let instruction = self.control.program.instructions[index];
        let parameters = CharacterPartParameters::parse(instruction.operands)
            .expect("profile decoder validated opcode 39 operands");
        let name = host
            .decode_layer_name(parameters.layer_name)
            .map_err(GraphicsStepError::Host)?;
        let name = self
            .named_strings
            .resolve(&name, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
        if let Some(layer) = scene.layers.get_mut(&name) {
            if layer.payload.kind == GraphicKind::Pna {
                if parameters.mode != 2 || parameters.visible != 1 {
                    return Err(GraphicsStepError::UnsupportedCharacterParts {
                        pc,
                        mode: parameters.mode,
                        visible: parameters.visible,
                    });
                }
                let indices: Vec<_> = parameters.indices().collect();
                layer.payload.payload = host
                    .prepare_character_parts(
                        &layer.payload.identity,
                        &layer.payload.payload,
                        &indices,
                    )
                    .map_err(GraphicsStepError::Host)?;
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: 0x39,
        }))
    }

    fn apply_graphic<H: GraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        state: GraphicsHostState,
        request: GraphicRequest,
        create: impl FnOnce(&mut H, &GraphicIdentity, bool, u8) -> Result<H::Payload, H::Error>,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        let GraphicRequest {
            resolved,
            kind,
            enabled,
            option,
            next_pc,
            opcode,
        } = request;
        let from = self.control.pc;
        let reuse = scene.layers.get(&resolved.layer_name).is_some_and(|old| {
            old.payload.kind == kind && old.payload.identity == resolved.identity
        });
        let replacement = if reuse {
            None
        } else {
            Some(
                create(host, &resolved.identity, enabled, option)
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
                .filter(|old| {
                    kind == GraphicKind::Standard && old.payload.kind == GraphicKind::Standard
                })
                .map(|old| (old.associated_name.clone(), old.payload.association_mode))
                .unwrap_or_default();
            let mut graphic =
                StandardGraphic::new(kind, resolved.identity, enabled, option, payload);
            graphic.association_mode = association_mode;
            let layer = SceneLayer {
                associated_name,
                payload: graphic,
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
                .option = option;
        }
        if state.notification_enabled && (!state.capture_object_present || has_mos) {
            host.notify_mos(has_mos);
        }
        self.control.pc = next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: next_pc,
            opcode,
        }))
    }

    fn step_layer_effect<H: GraphicsHost, E>(
        &mut self,
        scene: &mut SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        limits: crate::StringLimits,
    ) -> Result<ScriptStepOutcome, GraphicsStepError<H::Error>> {
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| GraphicsStepError::Session(SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        let end = instruction
            .operands
            .iter()
            .position(|&byte| byte == 0)
            .unwrap();
        let name = host
            .decode_layer_name(&instruction.operands[..end])
            .map_err(GraphicsStepError::Host)?;
        let name = self
            .named_strings
            .resolve(&name, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
        if let Some(layer) = scene.layers.get_mut(&name) {
            if instruction.opcode == 0x43 {
                layer.payload.effects.clear();
            } else {
                let id = i16::from_le_bytes(instruction.operands[end + 1..].try_into().unwrap());
                let effect = match id {
                    0 => LayerEffect::Monochrome,
                    1 => LayerEffect::Inverse,
                    2 => LayerEffect::BlurHorizontal,
                    3 => LayerEffect::BlurVertical,
                    4 => LayerEffect::BloomHorizontal,
                    5 => LayerEffect::BloomVertical,
                    19 => LayerEffect::BloomSquare,
                    11 => LayerEffect::ColorCombine,
                    16 => LayerEffect::PositionMap,
                    _ => return Err(GraphicsStepError::UnsupportedLayerEffect { pc, id }),
                };
                layer.payload.effects.push(effect);
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: pc,
            to: instruction.next_pc,
            opcode: instruction.opcode,
        }))
    }

    /// 0x45 validates all four float-encoded destination indices first. For
    /// properties 0..2 only three variables are written. Property 6 writes all
    /// four. Writes follow operand order.
    fn get_graphic_vector<H: GraphicsHost, E>(
        &mut self,
        scene: &SceneState<StandardGraphic<H::Payload>, E>,
        host: &mut H,
        limits: crate::StringLimits,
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
        let name = self
            .named_strings
            .resolve(&name, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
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
            let values: &[f32] = match property {
                0..=2 => &layer.payload.vectors[usize::from(property)],
                6 => &layer.payload.color,
                _ => {
                    return Err(GraphicsStepError::Session(
                        SessionError::UnsupportedLayerProperty { pc: from, property },
                    ));
                }
            };
            for (&destination, &value) in destinations.iter().zip(values) {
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
        limits: crate::StringLimits,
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
        let name = self
            .named_strings
            .resolve(&name, crate::StringMode::Expanded, limits)
            .map_err(GraphicsStepError::Name)?;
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
            match property {
                0..=2 => layer.payload.vectors[usize::from(property)].copy_from_slice(&values[..3]),
                6 => layer.payload.color = values,
                7 if values[2] == 0.0 || values[3] == 0.0 => layer.payload.source_rect = None,
                7 if values.iter().all(|value| value.is_finite())
                    && values[2] > 0.0
                    && values[3] > 0.0 =>
                {
                    layer.payload.source_rect = Some(values);
                }
                10 => layer.payload.secondary_mask_offset = [values[0], values[1]],
                11 => {
                    let option = values[0].trunc();
                    if !matches!(option, 0.0 | 1.0 | 6.0) {
                        return Err(GraphicsStepError::UnsupportedLayerDrawOption {
                            pc: from,
                            value_bits: values[0].to_bits(),
                        });
                    }
                    layer.payload.option = option as u8;
                }
                _ => {
                    return Err(GraphicsStepError::Session(
                        SessionError::UnsupportedLayerProperty { pc: from, property },
                    ));
                }
            }
        }
        self.control.pc = instruction.next_pc;
        Ok(ScriptStepOutcome::Control(StepOutcome::Advanced {
            from,
            to: instruction.next_pc,
            opcode: 0x46,
        }))
    }
}

use crate::NativeProgram;

/// Static requirements, never a claim that a record is reachable or will succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuntimeRequirement {
    ControlState,
    ScriptResolver,
    ReturnFrame,
    MessageWindowHost,
    SceneCaptureHost,
    NativeSnapshotResetHost,
    TitlePreloadHost,
    TitleMessageWindowResetHost,
    TitleMenuHost,
    MessageSkipHost,
    ShortcutRestrictionState,
    AutoSaveHost,
    TransitionHost,
    TransitionMaskHost,
    UnassociatedLiteralClearScene,
    TimerStateHost,
    UnsupportedTimerCallback,
    UnsupportedTransitionCallback,
    SceneStateHost,
    SceneEffectHost,
    LayerEffectHost,
    StandardGraphicsHost,
    SingleLayerOrderScene,
    LayerVectorHost,
    AnimationHost,
    BgmHost,
    SoundHost,
    AudioStopHost,
    AudioVolumeHost,
    FaceHost,
    SpeakerHost,
    TextHost,
    PnaGraphicsHost,
    PnaCharacterHost,
    PnaKeyHost,
    PnaPlaybackHost,
    LayerMaskHost,
    MovieHost,
    NamedEffectsHost,
    SceneShakeHost,
    ParallelScheduler,
    RootChoiceResolver,
    NamedStringState,
    UnsupportedSoundWait,
    UnsupportedAudioVolumeParameters,
    UnsupportedAnimationParameters,
    UnsupportedFaceParameters,
    UnsupportedPnaKeyParameters,
    UnsupportedPnaPlaybackParameters,
    UnsupportedNamedEffectParameters,
    UnsupportedSceneShakeParameters,
    UnsupportedMovieParameters,
    UnsupportedCharacterPartsParameters,
    UnsupportedLayerMaskSlot(u8),
    UnsupportedLayerProperty(u16),
    UnsupportedSceneEffect(i16),
    UnsupportedLayerEffect(i16),
    UnsupportedLayerSelector,
    UnsupportedChoiceAvailability { id: u16, mode: i8 },
    UnsupportedChoiceAction { id: u16, opcode: u8 },
    UnsupportedParallelRange,
    InvalidParallelTarget(u32),
    UnsupportedSceneCaptureMode(u8),
    UnsupportedCondition(u8),
    UnsupportedArithmetic(u8),
    Unimplemented,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstructionRequirement {
    pub pc: usize,
    pub opcode: u8,
    pub requirement: RuntimeRequirement,
}

impl NativeProgram<'_> {
    /// All top-level records, including records beyond the first execution blocker.
    /// For choices, the first unsupported availability or selectable action is
    /// reported on the parent 0x0F record.
    /// Resource, state, callback context, and resolved values still require
    /// runtime validation, including when the record names a specific host.
    pub fn runtime_requirements(&self) -> impl Iterator<Item = InstructionRequirement> + '_ {
        self.instructions.iter().map(|instruction| {
            use RuntimeRequirement::*;
            let requirement = match instruction.opcode {
                0x00 if self.origin.as_deref() == Some("TITLE") => TitlePreloadHost,
                0x01 if instruction.operands[0] & 0x3f > 5 => {
                    UnsupportedCondition(instruction.operands[0])
                }
                0x09 if instruction.operands[0] & 0x7f > 4 => {
                    UnsupportedArithmetic(instruction.operands[0])
                }
                0x01 | 0x02 | 0x06 | 0x09 | 0x0b | 0x0d | 0x0e => ControlState,
                0xfd if self.origin.as_deref() == Some("MAINMENU") => NativeSnapshotResetHost,
                0x04 | 0x07 => ScriptResolver,
                0x05 => ReturnFrame,
                0x0f => {
                    let choices =
                        advhd_script::native_choice::parse_choices(instruction.operands).unwrap();
                    if let Some(entry) = choices.iter().find(|entry| entry.availability_mode != 0) {
                        UnsupportedChoiceAvailability {
                            id: entry.id,
                            mode: entry.availability_mode,
                        }
                    } else if let Some(entry) =
                        choices.iter().find(|entry| entry.action_opcode != 0x07)
                    {
                        UnsupportedChoiceAction {
                            id: entry.id,
                            opcode: entry.action_opcode,
                        }
                    } else {
                        RootChoiceResolver
                    }
                }
                0x14 | 0x17 => TextHost,
                0x15 => SpeakerHost,
                0x16 => MessageWindowHost,
                0x19 => AutoSaveHost,
                0x1a if self.origin.as_deref() == Some("MAINMENU")
                    && instruction.operands == b"openTitle\0" =>
                {
                    TitleMenuHost
                }
                0x1c if matches!(
                    instruction.operands.strip_prefix(b"GetMsgSkip\0\0"),
                    Some([_, _, 1])
                ) =>
                {
                    MessageSkipHost
                }
                0x1c if matches!(
                    instruction.operands.strip_prefix(b"DisableSC\0\0"),
                    Some([0 | 1, 0, 1])
                ) =>
                {
                    ShortcutRestrictionState
                }
                0x1d if self.origin.as_deref() == Some("TITLE")
                    && instruction.operands == [0xff, 0xff] =>
                {
                    TitleMessageWindowResetHost
                }
                0x1e => BgmHost,
                0x1f | 0x29 | 0x2e => AudioStopHost,
                0x20 | 0x2a => {
                    let parameters = advhd_script::native_audio::AudioVolumeParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if crate::audio_volume::validate_audio_volume::<()>(&parameters, instruction.pc)
                        .is_ok()
                    {
                        AudioVolumeHost
                    } else {
                        UnsupportedAudioVolumeParameters
                    }
                }
                0x6e | 0x71 => NamedStringState,
                0x28 => {
                    let p =
                        advhd_script::native_audio::SoundParameters::parse(instruction.operands)
                            .unwrap();
                    if p.boolean_byte == 0 {
                        SoundHost
                    } else {
                        UnsupportedSoundWait
                    }
                }
                0x11 => TimerStateHost,
                0x12 => {
                    let p = advhd_script::native_timers::TimerWaitParameters::parse(
                        instruction.operands,
                    )
                    .expect("profile decoder validated timer operands");
                    if p.callback.is_empty() || p.mode == 0xff {
                        TimerStateHost
                    } else {
                        UnsupportedTimerCallback
                    }
                }
                0x57 => {
                    let end = instruction.operands.iter().position(|&b| b == 0).unwrap();
                    if instruction.operands[end + 1..] == [0, 0] {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x58 => AnimationHost,
                0x47 => {
                    let p = advhd_script::native_animation::AnimationParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if (matches!(p.group, 0..=3 | 10) && p.curve <= 3 && p.repeat == 0)
                        || (p.group == 1 && p.curve == 0 && p.repeat == -1)
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x48 => {
                    let p = advhd_script::native_animation::AnimationWaitParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if p.flag == 0
                        && p.callback.is_empty()
                        && matches!(p.wait_mode, 0 | 2 | 3)
                        && (p.repeat_override >= 0
                            || (p.repeat_override == -1 && matches!(p.wait_mode, 0 | 2)))
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x32 => {
                    if instruction.operands[..instruction.operands.len() - 1]
                        .iter()
                        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                    {
                        FaceHost
                    } else {
                        UnsupportedFaceParameters
                    }
                }
                0x33 => StandardGraphicsHost,
                0x34 => PnaGraphicsHost,
                0x35 => {
                    let p = advhd_script::native_movie::MovieLoadParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if (p.enabled, p.draw_option, p.audio) == (1, 1, 1) {
                        MovieHost
                    } else {
                        UnsupportedMovieParameters
                    }
                }
                0x39 => {
                    let p = advhd_script::native_graphics::CharacterPartParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if p.mode == 2 && p.visible == 1 {
                        PnaCharacterHost
                    } else {
                        UnsupportedCharacterPartsParameters
                    }
                }
                0x3a => {
                    let p = advhd_script::native_movie::MovieStartParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if p.position_mode == 0 && matches!(p.wait_mode, 1 | 2) {
                        MovieHost
                    } else {
                        UnsupportedMovieParameters
                    }
                }
                0x3d => match i16::from_le_bytes(instruction.operands.try_into().unwrap()) {
                    0..=3 | 11 => SceneEffectHost,
                    id => UnsupportedSceneEffect(id),
                },
                0x3e => SceneEffectHost,
                0x3f => SingleLayerOrderScene,
                0x40 => {
                    let p = advhd_script::native_graphics::LayerMaskParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if p.slot == 0 {
                        LayerMaskHost
                    } else {
                        UnsupportedLayerMaskSlot(p.slot)
                    }
                }
                0x42 => {
                    let start = instruction.operands.iter().position(|&b| b == 0).unwrap() + 1;
                    let id = i16::from_le_bytes(instruction.operands[start..].try_into().unwrap());
                    match id {
                        0..=5 | 11 | 16 | 19 => LayerEffectHost,
                        _ => UnsupportedLayerEffect(id),
                    }
                }
                0x43 => LayerEffectHost,
                0x45 | 0x46 => {
                    let start = instruction.operands.iter().position(|&b| b == 0).unwrap() + 1;
                    let property = u16::from_le_bytes(
                        instruction.operands[start..start + 2].try_into().unwrap(),
                    );
                    if matches!(property, 0..=2 | 6)
                        || (instruction.opcode == 0x46 && matches!(property, 7 | 10 | 11))
                    {
                        LayerVectorHost
                    } else {
                        UnsupportedLayerProperty(property)
                    }
                }
                0x37 if instruction.operands == b"*\0" => SceneStateHost,
                0x37 if instruction.operands[..instruction.operands.len() - 1]
                    .iter()
                    .all(|b| b.is_ascii() && !b".\\^$*+?()[]{}|".contains(b)) =>
                {
                    UnassociatedLiteralClearScene
                }
                0x37 => UnsupportedLayerSelector,
                0x51 => {
                    let p = advhd_script::native_pna::PnaKeyParameters::parse(instruction.operands)
                        .unwrap();
                    if p.fraction.is_finite() {
                        PnaKeyHost
                    } else {
                        UnsupportedPnaKeyParameters
                    }
                }
                0x6b => PnaKeyHost,
                0x52 => {
                    let p =
                        advhd_script::native_pna::PnaPlayParameters::parse(instruction.operands)
                            .unwrap();
                    if p.repeats == 0
                        && p.mode <= 3
                        && (p.mode != 3 || !p.callback.is_empty())
                        && [p.duration, p.delay]
                            .iter()
                            .all(|value| (0.0..2147483648.0).contains(&(value * 1000.0)))
                    {
                        PnaPlaybackHost
                    } else {
                        UnsupportedPnaPlaybackParameters
                    }
                }
                0x56 => {
                    let p =
                        advhd_script::native_noise::NoiseParameters::parse(instruction.operands)
                            .unwrap();
                    let accepted = match p.kind {
                        0 => crate::rain::RainConfig::from_parameters(p).is_some(),
                        5 => crate::noise::NoiseEffect::from_parameters(p, |_| Vec::new()).is_ok(),
                        _ => false,
                    };
                    if accepted {
                        NamedEffectsHost
                    } else {
                        UnsupportedNamedEffectParameters
                    }
                }
                0x5c => NamedEffectsHost,
                0x64 if instruction.operands[0] == 0 => SceneCaptureHost,
                0x64 => UnsupportedSceneCaptureMode(instruction.operands[0]),
                0x65 if instruction.operands[12..] == [0] => TransitionHost,
                0x65 => UnsupportedTransitionCallback,
                0x66 => TransitionMaskHost,
                0x67 => {
                    let p =
                        advhd_script::native_shake::ShakeParameters::parse(instruction.operands)
                            .unwrap();
                    let kind_supported = match p.kind {
                        2 => p.stage == 2 && p.repeats == -1 && p.wait_mode == 0,
                        3 => p.repeats >= 0,
                        4 => p.stage == 2 && p.repeats == 0,
                        _ => false,
                    };
                    if kind_supported
                        && (p.wait_mode == 0 || (p.wait_mode == 2 && p.stage == 2))
                        && (0.0..2147483648.0).contains(&(p.seconds * 1000.0))
                        && p.values[2..] == [0.0, 0.0]
                        && p.values[..2]
                            .iter()
                            .all(|value| (0.0..2147483648.0).contains(value))
                    {
                        SceneShakeHost
                    } else {
                        UnsupportedSceneShakeParameters
                    }
                }
                0x68 => SceneShakeHost,
                0x97 => {
                    let args = instruction.operands;
                    let values: &[[u8; 4]; 4] = args[3..].as_chunks::<4>().0.try_into().unwrap();
                    let values = values.map(f32::from_le_bytes);
                    if args[..3] == [2, 0, 0]
                        && values[..2]
                            .iter()
                            .all(|value| value.is_finite() && *value > 0.0)
                        && values[2].is_finite()
                        && values[3] == 0.0
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x98 => {
                    let p = advhd_script::native_animation::AnimationParameters::parse_scene(
                        instruction.operands,
                    )
                    .unwrap();
                    if (p.group, p.curve, p.indirect_mask, p.repeat) == (2, 2, 0, 0)
                        && p.delay_seconds == 0.0
                        && p.values[2..] == [0.0; 2]
                        && p.values[..2]
                            .iter()
                            .all(|value| value.is_finite() && *value >= 0.0)
                        && (1.0..2147483648.0).contains(&(p.duration_seconds * 1000.0))
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x99 => {
                    let p = advhd_script::native_animation::AnimationWaitParameters::parse_scene(
                        instruction.operands,
                    )
                    .unwrap();
                    if p.repeat_override == 0
                        && matches!(p.wait_mode, 0 | 2)
                        && p.flag == 0
                        && p.callback.is_empty()
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0xe6 => {
                    let p = advhd_script::native_parallel::ParallelParameters::parse(
                        instruction.operands,
                    )
                    .unwrap();
                    if !u32::try_from(instruction.next_pc)
                        .is_ok_and(|start| crate::parallel::ParallelSchedule::new(start, p).is_ok())
                    {
                        UnsupportedParallelRange
                    } else if let Some(target) =
                        [p.split_pc, p.end_pc].into_iter().find(|&target| {
                            !self
                                .index(target as usize)
                                .is_ok_and(|index| index < self.instructions.len())
                        })
                    {
                        InvalidParallelTarget(target)
                    } else {
                        ParallelScheduler
                    }
                }
                _ => Unimplemented,
            };
            InstructionRequirement {
                pc: instruction.pc,
                opcode: instruction.opcode,
                requirement,
            }
        })
    }
}

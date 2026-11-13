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
    AutoSaveHost,
    TransitionHost,
    TransitionMaskHost,
    UnassociatedLiteralClearScene,
    TimerStateHost,
    UnsupportedTimerCallback,
    UnsupportedTransitionCallback,
    SceneStateHost,
    SceneEffectHost,
    StandardGraphicsHost,
    SingleLayerOrderScene,
    LayerVectorHost,
    AnimationHost,
    BgmHost,
    SoundHost,
    NamedStringState,
    UnsupportedSoundWait,
    UnsupportedAnimationParameters,
    UnsupportedLayerProperty(u16),
    UnsupportedSceneEffect(i16),
    UnsupportedLayerSelector,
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
    /// Selection bodies remain covered by their unimplemented 0x0F parent; no
    /// claim is made about the execution or support of their embedded handlers.
    pub fn runtime_requirements(&self) -> impl Iterator<Item = InstructionRequirement> + '_ {
        self.instructions.iter().map(|instruction| {
            use RuntimeRequirement::*;
            let requirement = match instruction.opcode {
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
                0x16 => MessageWindowHost,
                0x19 => AutoSaveHost,
                0x1e => BgmHost,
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
                    if (p.group <= 3 && p.curve <= 3 && p.repeat == 0)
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
                        && p.repeat_override >= 0
                    {
                        AnimationHost
                    } else {
                        UnsupportedAnimationParameters
                    }
                }
                0x33 => StandardGraphicsHost,
                0x3d => match i16::from_le_bytes(instruction.operands.try_into().unwrap()) {
                    0..=3 | 11 => SceneEffectHost,
                    id => UnsupportedSceneEffect(id),
                },
                0x3e => SceneEffectHost,
                0x3f => SingleLayerOrderScene,
                0x45 | 0x46 => {
                    let start = instruction.operands.iter().position(|&b| b == 0).unwrap() + 1;
                    let property = u16::from_le_bytes(
                        instruction.operands[start..start + 2].try_into().unwrap(),
                    );
                    if property <= 2 {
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
                0x64 if instruction.operands[0] == 0 => SceneCaptureHost,
                0x64 => UnsupportedSceneCaptureMode(instruction.operands[0]),
                0x65 if instruction.operands[12..] == [0] => TransitionHost,
                0x65 => UnsupportedTransitionCallback,
                0x66 => TransitionMaskHost,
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

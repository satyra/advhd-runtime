//! Experimental native-profile control subset. Unsupported effects always stop.
pub mod noise;
pub mod parallel;
pub mod rain;
use advhd_script::{DecodeError, Decoder, Instruction, Profile};

mod animation_scalar;
mod animation_session;
mod bgm_session;
mod choice;
pub use animation_session::AnimationError;
pub use bgm_session::{BgmError, BgmHost, BgmStart};
pub use choice::ChoiceError;
mod sound_pan;
mod sound_session;
pub use sound_pan::{
    associated_pan, mono_pan_matrix, planar_pan_x, PanReference, PanSlot, PanTable,
};
pub use sound_session::{SoundError, SoundHost, SoundStart};
mod named_strings;
pub use named_strings::{
    NamedStringError, NamedStringStepError, NamedStrings, StringLimits, StringMode,
};
mod clear_layer;
pub use animation_scalar::{AnimationCurve, OneShotAnimationScalar};
mod face;
mod graphics;
pub use face::{FaceError, FaceHost};
mod pna_animation;
pub use pna_animation::{
    PnaAnimationBank, PnaKey, PnaKeyError, PnaPlayError, PnaStepError, PnaTrack,
};
mod position_animation;
pub use position_animation::{
    PositionAnimationBank, PositionAnimationError, PositionAnimationSegment,
};
mod scene;
pub use graphics::{
    GraphicIdentity, GraphicKind, GraphicsHost, GraphicsHostState, GraphicsStepError, LayerEffect,
    PnaCharacterHost, PnaGraphicsHost, ResolvedGraphic, StandardGraphic,
};
pub use scene::{NamedSceneEvent, SceneLayer, SceneState};
mod coverage;
pub use clear_layer::clear_layer_cancels_event;
mod timer_bank;
mod timer_session;
pub use timer_session::{TimerError, TimerSettings};
mod timer_clock;
pub use timer_bank::TimerBank;
mod transition_clock;
pub use timer_clock::{TimerClock, TimerScale};
mod transition_completion;
mod transition_driver;
mod transition_mask;
mod transition_session;
pub use transition_clock::{TransitionClock, TransitionClockPhase};
pub use transition_completion::{
    consume_selected_transition, consume_transition_notification, TransitionCompletionHost,
};
pub use transition_driver::{OneShotTransitionDriver, TransitionTick};
pub use transition_mask::{TransitionMaskError, TransitionMaskHost};
pub use transition_session::{TransitionError, TransitionHost, TransitionSettings};
mod scene_capture;
mod session;
mod snapshot;
pub use coverage::{InstructionRequirement, RuntimeRequirement};
pub use scene_capture::{SceneCaptureProgress, SceneCaptureRequest};
pub use session::{NativeScriptVm, ScriptStepOutcome, SessionError};
pub use snapshot::{SnapshotError, VmSnapshot, VM_SNAPSHOT_VERSION};
mod message_window;
mod text_markup;
pub use text_markup::{TextMarkup, UnsupportedTextMarkup, XSpan};
mod speaker;
pub use speaker::{SpeakerError, SpeakerHost};
mod read_lines;
pub use read_lines::{InvalidReadLine, ReadLines};
mod text_history;
pub use text_history::{HistoryFinalize, TextHistoryEntry, TextHistoryRecord, UnvoicedTextHistory};
mod text_session;
pub use text_session::{
    TextAdvance, TextAdvanceHost, TextError, TextHistoryContext, TextHost, TextState,
    TextSubmission, TextWait,
};
mod runner;
pub use message_window::{
    MessageWindowOperation, MessageWindowPhase, MessageWindowProgress, MessageWindowRequest,
};
pub use runner::{ExecutionLocation, ReturnFrame, RunOutcome, RunStop, StepTrace};

#[derive(Debug)]
pub struct NativeProgram<'a> {
    instructions: Vec<Instruction<'a>>,
    body_len: usize,
    origin: Option<String>,
}

impl<'a> NativeProgram<'a> {
    pub fn decode(body: &'a [u8], max_instructions: usize) -> Result<Self, VmError> {
        let mut decoder = Decoder::new(body, Profile::AdvHd19910Candidate);
        let mut instructions = Vec::new();
        while let Some(instruction) = decoder.next_instruction().map_err(VmError::Decode)? {
            if instructions.len() == max_instructions {
                return Err(VmError::InstructionLimit {
                    pc: instruction.pc,
                    limit: max_instructions,
                });
            }
            instructions.push(instruction);
        }
        Ok(Self {
            instructions,
            body_len: body.len(),
            origin: None,
        })
    }

    /// Diagnostic provenance supplied by the host, not a resource lookup policy.
    pub fn with_origin(mut self, origin: String) -> Self {
        self.origin = Some(origin);
        self
    }

    /// Decoded top-level records of this exact script body.
    pub fn instructions(&self) -> &[Instruction<'a>] {
        &self.instructions
    }

    fn index(&self, pc: usize) -> Result<usize, VmError> {
        if pc == self.body_len {
            return Ok(self.instructions.len());
        }
        self.instructions
            .binary_search_by_key(&pc, |i| i.pc)
            .map_err(|_| VmError::InvalidPc { pc })
    }
}

#[derive(Clone)]
pub struct NativeControlVm<'program, 'bytes> {
    program: &'program NativeProgram<'bytes>,
    flags: Vec<bool>,
    numbers: Vec<f32>,
    pc: usize,
}

impl<'program, 'bytes> NativeControlVm<'program, 'bytes> {
    pub fn new(
        program: &'program NativeProgram<'bytes>,
        initial_flags: Vec<bool>,
        entry_pc: usize,
    ) -> Result<Self, VmError> {
        Self::with_numbers(program, initial_flags, Vec::new(), entry_pc)
    }

    /// Numeric storage is supplied by the host; capacity/defaults are not inferred.
    pub fn with_numbers(
        program: &'program NativeProgram<'bytes>,
        initial_flags: Vec<bool>,
        initial_numbers: Vec<f32>,
        entry_pc: usize,
    ) -> Result<Self, VmError> {
        program.index(entry_pc)?;
        Ok(Self {
            program,
            flags: initial_flags,
            numbers: initial_numbers,
            pc: entry_pc,
        })
    }

    pub fn pc(&self) -> usize {
        self.pc
    }
    pub fn flags(&self) -> &[bool] {
        &self.flags
    }
    pub fn numbers(&self) -> &[f32] {
        &self.numbers
    }

    pub fn step(&mut self) -> Result<StepOutcome, VmError> {
        let position = self.program.index(self.pc)?;
        if position == self.program.instructions.len() {
            return Ok(StepOutcome::AtEndOfBody);
        }
        let instruction = self.program.instructions[position];
        let args = instruction.operands;
        let mut next = instruction.next_pc;
        let mut write = None;
        let mut numeric_write = None;
        match instruction.opcode {
            0x02 | 0x06 => next = u32::from_le_bytes(args[..4].try_into().unwrap()) as usize,
            0x0B => {
                let index = self.flag_index(args)?;
                write = Some((index..index + 1, args[2] != 0));
            }
            0x0E => {
                let count = i16::from_le_bytes(args[2..4].try_into().unwrap());
                if count > 0 {
                    let start = self.flag_index(args)?;
                    let end = start + count as usize;
                    if end > self.flags.len() {
                        return Err(VmError::FlagRangeOutOfBounds {
                            pc: self.pc,
                            start,
                            end,
                            count: self.flags.len(),
                        });
                    }
                    write = Some((start..end, args[4] != 0));
                }
            }
            0x0D => {
                let count = i16::from_le_bytes(args[2..4].try_into().unwrap());
                if count > 0 {
                    let start = self.number_index(args)?;
                    let end = start + count as usize;
                    if end > self.numbers.len() {
                        return Err(VmError::NumberRangeOutOfBounds {
                            pc: self.pc,
                            start,
                            end,
                            count: self.numbers.len(),
                        });
                    }
                    let value = f32::from_le_bytes(args[4..8].try_into().unwrap());
                    numeric_write = Some((start..end, value));
                }
            }
            0x09 => {
                let config = args[0];
                if config & 0x7f > 4 {
                    return Err(VmError::UnsupportedArithmetic {
                        pc: self.pc,
                        config,
                    });
                }
                let index = self.number_index(&args[1..])?;
                let left = self.numbers[index];
                let mut right = f32::from_le_bytes(args[3..7].try_into().unwrap());
                if config & 0x80 != 0 {
                    right = self.indirect_number(right)?;
                }
                let value = match config & 0x7f {
                    0 => right,
                    1 => right + left,
                    2 => left - right,
                    3 => right * left,
                    4 if right == 0.0 => return Err(VmError::DivisionByZero { pc: self.pc }),
                    4 => left / right,
                    _ => unreachable!(),
                };
                numeric_write = Some((index..index + 1, value));
            }
            0x01 => {
                let config = args[0];
                if config & 0x3f > 5 {
                    return Err(VmError::UnsupportedCondition {
                        pc: self.pc,
                        config,
                    });
                }
                let mut right = f32::from_le_bytes(args[3..7].try_into().unwrap());
                let condition = if config & 0x80 != 0 {
                    let left = self.numbers[self.number_index(&args[1..])?];
                    if config & 0x40 != 0 {
                        right = self.indirect_number(right)?;
                    }
                    match config & 0x3f {
                        0 => left >= right,
                        1 => left <= right,
                        2 => left == right,
                        3 => left != right,
                        4 => left > right,
                        5 => left < right,
                        _ => unreachable!(),
                    }
                } else {
                    let left = self.flags[self.flag_index(&args[1..])?];
                    let right = if config & 0x40 != 0 {
                        self.indirect_flag(right)?
                    } else {
                        right != 0.0
                    };
                    match config & 0x3f {
                        0 => left >= right,
                        1 => left <= right,
                        2 => left == right,
                        3 => left != right,
                        4 => left & !right,
                        5 => !left & right,
                        _ => unreachable!(),
                    }
                };
                if !condition {
                    let primary = u32::from_le_bytes(args[7..11].try_into().unwrap());
                    let fallback = u32::from_le_bytes(args[11..15].try_into().unwrap());
                    next = (if primary != 0 { primary } else { fallback }) as usize;
                }
            }
            opcode => {
                return Err(VmError::UnsupportedOpcode {
                    pc: self.pc,
                    opcode,
                })
            }
        }
        self.program.index(next)?;
        if let Some((range, value)) = write {
            self.flags[range].fill(value);
        }
        if let Some((range, value)) = numeric_write {
            self.numbers[range].fill(value);
        }
        let from = self.pc;
        self.pc = next;
        Ok(StepOutcome::Advanced {
            from,
            to: next,
            opcode: instruction.opcode,
        })
    }

    fn indirect_number(&self, value: f32) -> Result<f32, VmError> {
        Ok(self.numbers[self.float_number_index(value)?])
    }

    fn float_number_index(&self, value: f32) -> Result<usize, VmError> {
        // CVTTSS2SI is not Rust's saturating float-to-int cast.
        if !(-2147483648.0..2147483648.0).contains(&value) {
            return Err(VmError::InvalidIndirectNumberIndex {
                pc: self.pc,
                bits: value.to_bits(),
            });
        }
        let index = value as i32;
        if index < 0 || index as usize >= self.numbers.len() {
            return Err(VmError::IndirectNumberIndexOutOfBounds {
                pc: self.pc,
                index,
                count: self.numbers.len(),
            });
        }
        Ok(index as usize)
    }

    fn indirect_flag(&self, value: f32) -> Result<bool, VmError> {
        if !(-2147483648.0..2147483648.0).contains(&value) {
            return Err(VmError::InvalidIndirectFlagIndex {
                pc: self.pc,
                bits: value.to_bits(),
            });
        }
        let index = value as i32;
        if index < 0 || index as usize >= self.flags.len() {
            return Err(VmError::IndirectFlagIndexOutOfBounds {
                pc: self.pc,
                index,
                count: self.flags.len(),
            });
        }
        Ok(self.flags[index as usize])
    }

    fn number_index(&self, bytes: &[u8]) -> Result<usize, VmError> {
        let index = i16::from_le_bytes(bytes[..2].try_into().unwrap());
        if index < 0 || index as usize >= self.numbers.len() {
            return Err(VmError::NumberIndexOutOfBounds {
                pc: self.pc,
                index,
                count: self.numbers.len(),
            });
        }
        Ok(index as usize)
    }

    fn flag_index(&self, bytes: &[u8]) -> Result<usize, VmError> {
        let index = i16::from_le_bytes(bytes[..2].try_into().unwrap());
        if index < 0 || index as usize >= self.flags.len() {
            return Err(VmError::FlagIndexOutOfBounds {
                pc: self.pc,
                index,
                count: self.flags.len(),
            });
        }
        Ok(index as usize)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepOutcome {
    Advanced { from: usize, to: usize, opcode: u8 },
    AtEndOfBody,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VmError {
    Decode(DecodeError),
    InstructionLimit {
        pc: usize,
        limit: usize,
    },
    InvalidPc {
        pc: usize,
    },
    UnsupportedOpcode {
        pc: usize,
        opcode: u8,
    },
    UnsupportedCondition {
        pc: usize,
        config: u8,
    },
    UnsupportedArithmetic {
        pc: usize,
        config: u8,
    },
    DivisionByZero {
        pc: usize,
    },
    InvalidIndirectNumberIndex {
        pc: usize,
        bits: u32,
    },
    InvalidIndirectFlagIndex {
        pc: usize,
        bits: u32,
    },
    IndirectFlagIndexOutOfBounds {
        pc: usize,
        index: i32,
        count: usize,
    },
    IndirectNumberIndexOutOfBounds {
        pc: usize,
        index: i32,
        count: usize,
    },
    NumberRangeOutOfBounds {
        pc: usize,
        start: usize,
        end: usize,
        count: usize,
    },
    NumberIndexOutOfBounds {
        pc: usize,
        index: i16,
        count: usize,
    },
    FlagIndexOutOfBounds {
        pc: usize,
        index: i16,
        count: usize,
    },
    FlagRangeOutOfBounds {
        pc: usize,
        start: usize,
        end: usize,
        count: usize,
    },
}

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(error) => error.fmt(f),
            Self::InstructionLimit { pc, limit } => {
                write!(f, "VM instruction limit {limit} exceeded at 0x{pc:X}")
            }
            Self::InvalidPc { pc } => {
                write!(f, "VM PC 0x{pc:X} is not a record boundary or body end")
            }
            Self::UnsupportedOpcode { pc, opcode } => {
                write!(f, "VM at 0x{pc:X}: unsupported opcode 0x{opcode:02X}")
            }
            Self::UnsupportedCondition { pc, config } => {
                write!(f, "VM at 0x{pc:X}: unsupported condition 0x{config:02X}")
            }
            Self::FlagIndexOutOfBounds { pc, index, count } => write!(
                f,
                "VM at 0x{pc:X}: flag index {index} outside count {count}"
            ),
            Self::FlagRangeOutOfBounds {
                pc,
                start,
                end,
                count,
            } => {
                write!(
                    f,
                    "flag range {start}..{end} at PC {pc:#x} exceeds {count} flags"
                )
            }
            Self::UnsupportedArithmetic { pc, config } => {
                write!(f, "VM at 0x{pc:X}: unsupported arithmetic 0x{config:02X}")
            }
            Self::InvalidIndirectFlagIndex { pc, bits } => write!(
                f,
                "VM at 0x{pc:X}: invalid indirect flag index bits 0x{bits:08X}"
            ),
            Self::IndirectFlagIndexOutOfBounds { pc, index, count } => write!(
                f,
                "VM at 0x{pc:X}: indirect flag index {index} outside count {count}"
            ),
            Self::DivisionByZero { pc } => write!(f, "VM at 0x{pc:X}: division by zero"),
            Self::InvalidIndirectNumberIndex { pc, bits } => write!(
                f,
                "VM at 0x{pc:X}: invalid indirect index bits 0x{bits:08X}"
            ),
            Self::IndirectNumberIndexOutOfBounds { pc, index, count } => write!(
                f,
                "VM at 0x{pc:X}: indirect number index {index} outside count {count}"
            ),
            Self::NumberRangeOutOfBounds {
                pc,
                start,
                end,
                count,
            } => write!(
                f,
                "VM at 0x{pc:X}: number range {start}..{end} outside count {count}"
            ),
            Self::NumberIndexOutOfBounds { pc, index, count } => write!(
                f,
                "VM at 0x{pc:X}: number index {index} outside count {count}"
            ),
        }
    }
}

impl std::error::Error for VmError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            _ => None,
        }
    }
}

mod pna_session;
pub use pna_session::{PnaAnimationHost, PnaPlaybackError};

mod layer_order;
pub use layer_order::LayerOrderError;

mod audio_stop;
pub use audio_stop::{AudioStop, AudioStopError, AudioStopHost};
mod audio_volume;
pub use audio_volume::{AudioVolumeError, AudioVolumeHost, AudioVolumeKind};

mod scene_shake;
pub use scene_shake::{SceneShake, SceneShakeFrame, ShakeError, ShakeValueError};

mod callback_session;
pub use callback_session::PnaCallbackDispatch;

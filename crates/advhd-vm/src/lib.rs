//! Experimental native-profile control subset. Unsupported effects always stop.
use advhd_script::{DecodeError, Decoder, Instruction, Profile};

#[derive(Debug)]
pub struct NativeProgram<'a> {
    instructions: Vec<Instruction<'a>>,
    body_len: usize,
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
        })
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

pub struct NativeControlVm<'program, 'bytes> {
    program: &'program NativeProgram<'bytes>,
    flags: Vec<bool>,
    pc: usize,
}

impl<'program, 'bytes> NativeControlVm<'program, 'bytes> {
    pub fn new(
        program: &'program NativeProgram<'bytes>,
        initial_flags: Vec<bool>,
        entry_pc: usize,
    ) -> Result<Self, VmError> {
        program.index(entry_pc)?;
        Ok(Self {
            program,
            flags: initial_flags,
            pc: entry_pc,
        })
    }

    pub fn pc(&self) -> usize {
        self.pc
    }
    pub fn flags(&self) -> &[bool] {
        &self.flags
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
        match instruction.opcode {
            0x02 | 0x06 => next = u32::from_le_bytes(args[..4].try_into().unwrap()) as usize,
            0x0B => {
                let index = self.flag_index(args)?;
                write = Some((index, args[2] != 0));
            }
            0x01 => {
                let config = args[0];
                if config > 5 {
                    return Err(VmError::UnsupportedCondition {
                        pc: self.pc,
                        config,
                    });
                }
                let index = self.flag_index(&args[1..])?;
                let left = self.flags[index];
                let right = f32::from_le_bytes(args[3..7].try_into().unwrap()) != 0.0;
                let condition = match config {
                    0 => left >= right,
                    1 => left <= right,
                    2 => left == right,
                    3 => left != right,
                    4 => left & !right,
                    5 => !left & right,
                    _ => unreachable!(),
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
        if let Some((index, value)) = write {
            self.flags[index] = value;
        }
        let from = self.pc;
        self.pc = next;
        Ok(StepOutcome::Advanced {
            from,
            to: next,
            opcode: instruction.opcode,
        })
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
    InstructionLimit { pc: usize, limit: usize },
    InvalidPc { pc: usize },
    UnsupportedOpcode { pc: usize, opcode: u8 },
    UnsupportedCondition { pc: usize, config: u8 },
    FlagIndexOutOfBounds { pc: usize, index: i16, count: usize },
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

//! Static inspection of the observed executable's direct PC writes.
use crate::{DecodeError, Decoder, Profile};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetLocation {
    InstructionStart,
    BodyEnd,
    InsideInstruction,
    OutsideBody,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectTransfer {
    pub source_pc: usize,
    pub opcode: u8,
    pub target: u32,
    pub location: TargetLocation,
}

#[derive(Debug, Eq, PartialEq)]
pub struct NativeFlowAudit {
    pub instruction_count: usize,
    pub transfers: Vec<DirectTransfer>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlowAuditError {
    Decode(DecodeError),
    InstructionLimit { limit: usize, pc: usize },
}

impl std::fmt::Display for FlowAuditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(error) => error.fmt(f),
            Self::InstructionLimit { limit, pc } => {
                write!(f, "WS2 flow audit exceeds {limit} instructions at 0x{pc:X}")
            }
        }
    }
}

impl std::error::Error for FlowAuditError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::InstructionLimit { .. } => None,
        }
    }
}

/// Inspect top-level 01/02/06 targets without evaluating conditions or executing scripts.
/// The input must be a restored native-profile body, excluding the raw footer.
pub fn audit_native_direct_transfers(
    body: &[u8],
    max_instructions: usize,
) -> Result<NativeFlowAudit, FlowAuditError> {
    let mut decoder = Decoder::new(body, Profile::AdvHd19910Candidate);
    let mut starts = Vec::new();
    let mut candidates = Vec::new();
    while let Some(instruction) = decoder.next_instruction().map_err(FlowAuditError::Decode)? {
        if starts.len() == max_instructions {
            return Err(FlowAuditError::InstructionLimit {
                limit: max_instructions,
                pc: instruction.pc,
            });
        }
        starts.push(instruction.pc);
        let target = match instruction.opcode {
            0x02 | 0x06 => Some(u32::from_le_bytes(
                instruction.operands[..4].try_into().unwrap(),
            )),
            0x01 => {
                let primary = u32::from_le_bytes(instruction.operands[7..11].try_into().unwrap());
                let fallback = u32::from_le_bytes(instruction.operands[11..15].try_into().unwrap());
                Some(if primary != 0 { primary } else { fallback })
            }
            _ => None,
        };
        if let Some(target) = target {
            candidates.push((instruction.pc, instruction.opcode, target));
        }
    }
    let transfers = candidates
        .into_iter()
        .map(|(source_pc, opcode, target)| {
            let offset = target as usize;
            let location = if offset == body.len() {
                TargetLocation::BodyEnd
            } else if offset > body.len() {
                TargetLocation::OutsideBody
            } else if starts.binary_search(&offset).is_ok() {
                TargetLocation::InstructionStart
            } else {
                TargetLocation::InsideInstruction
            };
            DirectTransfer {
                source_pc,
                opcode,
                target,
                location,
            }
        })
        .collect();
    Ok(NativeFlowAudit {
        instruction_count: starts.len(),
        transfers,
    })
}

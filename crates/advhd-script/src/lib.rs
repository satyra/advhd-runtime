//! Read-only structural decoding of already restored WS2 bytes.

pub mod native_noise;
use std::{error::Error, fmt};

mod envelope;
mod flow;
pub mod native_animation;
pub mod native_audio;
pub mod native_effects;
pub mod native_graphics;
pub mod native_layer_order;
pub mod native_movie;
pub mod native_parallel;
pub mod native_pna;
pub mod native_text;
pub mod native_timers;
pub use envelope::{Footer8Envelope, MissingFooter};
pub use flow::{
    audit_native_direct_transfers, DirectTransfer, FlowAuditError, NativeFlowAudit, TargetLocation,
};

/// An explicitly selected set of WS2 record layouts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    /// A sample-backed subset of the DarthFly 1.9 tool mode.
    DarthFly19Candidate,
    /// Observed 1.9.9.10 executable layouts; decoded body excludes the raw footer.
    AdvHd19910Candidate,
}

impl Profile {
    fn registry(self) -> &'static [(u8, &'static [Field])] {
        match self {
            Self::DarthFly19Candidate => DARTHFLY_19_CANDIDATE,
            Self::AdvHd19910Candidate => ADVHD_19910_CANDIDATE,
        }
    }

    /// Opcodes with a registered layout in this profile, in ascending order.
    pub fn supported_opcodes(self) -> impl ExactSizeIterator<Item = u8> {
        self.registry().iter().map(|&(opcode, _)| opcode)
    }
}

#[derive(Clone, Copy)]
enum Field {
    Fixed(usize),
    NulTerminated,
    CountedU16,
    CountedStrings,
}

const DARTHFLY_19_CANDIDATE: &[(u8, &[Field])] = &[
    (0x04, &[Field::NulTerminated]),
    (0x05, &[]),
    (0x0B, &[Field::Fixed(3)]),
    (0x16, &[Field::Fixed(2)]),
    (
        0x1E,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(17)],
    ),
    (0x37, &[Field::NulTerminated]),
    (0x38, &[Field::NulTerminated, Field::Fixed(1)]),
    (
        0x51,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(7)],
    ),
    (0x53, &[Field::NulTerminated, Field::NulTerminated]),
    (0x64, &[Field::Fixed(1)]),
    (0x6F, &[Field::NulTerminated]),
    (0xFF, &[Field::Fixed(8)]),
];

const ADVHD_19910_CANDIDATE: &[(u8, &[Field])] = &[
    (0x00, &[]),
    (0x01, &[Field::Fixed(15)]),
    (0x02, &[Field::Fixed(4)]),
    (0x04, &[Field::NulTerminated]),
    (0x05, &[]),
    (0x06, &[Field::Fixed(4)]),
    (0x07, &[Field::NulTerminated]),
    (0x08, &[Field::Fixed(1)]),
    (0x09, &[Field::Fixed(7)]),
    (0x0B, &[Field::Fixed(3)]),
    (0x0D, &[Field::Fixed(8)]),
    (0x0E, &[Field::Fixed(5)]),
    (0x0F, &[Field::Fixed(1)]),
    (0x11, &[Field::NulTerminated, Field::Fixed(5)]),
    (
        0x12,
        &[Field::NulTerminated, Field::Fixed(1), Field::NulTerminated],
    ),
    (0x13, &[]),
    (
        0x14,
        &[
            Field::Fixed(4),
            Field::NulTerminated,
            Field::NulTerminated,
            Field::Fixed(1),
        ],
    ),
    (0x15, &[Field::NulTerminated, Field::Fixed(1)]),
    (0x16, &[Field::Fixed(2)]),
    (0x17, &[]),
    (0x1A, &[Field::NulTerminated]),
    (0x1B, &[Field::Fixed(1)]),
    (
        0x1C,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(3)],
    ),
    (0x1D, &[Field::Fixed(2)]),
    (
        0x1E,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(17)],
    ),
    (0x1F, &[Field::NulTerminated, Field::Fixed(4)]),
    (0x20, &[Field::NulTerminated, Field::Fixed(6)]),
    (
        0x28,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(22)],
    ),
    (0x29, &[Field::NulTerminated, Field::Fixed(4)]),
    (0x2A, &[Field::NulTerminated, Field::Fixed(6)]),
    (0x2E, &[]),
    (0x32, &[Field::NulTerminated]),
    (
        0x33,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(2)],
    ),
    (
        0x34,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(2)],
    ),
    (
        0x35,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(3)],
    ),
    (0x37, &[Field::NulTerminated]),
    (0x38, &[Field::NulTerminated, Field::Fixed(1)]),
    (
        0x39,
        &[Field::NulTerminated, Field::Fixed(2), Field::CountedU16],
    ),
    (0x3A, &[Field::NulTerminated, Field::Fixed(2)]),
    (0x3D, &[Field::Fixed(2)]),
    (0x3E, &[]),
    (0x3F, &[Field::CountedStrings]),
    (
        0x40,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(1)],
    ),
    (0x42, &[Field::NulTerminated, Field::Fixed(2)]),
    (0x43, &[Field::NulTerminated]),
    (0x45, &[Field::NulTerminated, Field::Fixed(18)]),
    (0x46, &[Field::NulTerminated, Field::Fixed(19)]),
    (
        0x47,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(30)],
    ),
    (
        0x48,
        &[
            Field::NulTerminated,
            Field::NulTerminated,
            Field::Fixed(4),
            Field::NulTerminated,
        ],
    ),
    (
        0x51,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(7)],
    ),
    (
        0x52,
        &[
            Field::NulTerminated,
            Field::NulTerminated,
            Field::Fixed(11),
            Field::NulTerminated,
        ],
    ),
    (0x53, &[Field::NulTerminated, Field::NulTerminated]),
    (
        0x56,
        &[
            Field::NulTerminated,
            Field::Fixed(67),
            Field::NulTerminated,
            Field::Fixed(2),
            Field::NulTerminated,
            Field::NulTerminated,
            Field::Fixed(4),
        ],
    ),
    (0x57, &[Field::NulTerminated, Field::Fixed(2)]),
    (0x58, &[Field::NulTerminated, Field::NulTerminated]),
    (0x5C, &[Field::NulTerminated]),
    (0x64, &[Field::Fixed(1)]),
    (0x65, &[Field::Fixed(12), Field::NulTerminated]),
    (0x66, &[Field::NulTerminated]),
    (0x67, &[Field::Fixed(25)]),
    (0x68, &[Field::Fixed(1)]),
    (0x6B, &[Field::NulTerminated, Field::NulTerminated]),
    (0x6E, &[Field::NulTerminated, Field::NulTerminated]),
    (0x6F, &[Field::NulTerminated]),
    (0x71, &[]),
    (0x97, &[Field::Fixed(19)]),
    (0x98, &[Field::NulTerminated, Field::Fixed(30)]),
    (
        0x99,
        &[Field::NulTerminated, Field::Fixed(4), Field::NulTerminated],
    ),
    (0x9F, &[Field::NulTerminated, Field::Fixed(1)]),
    (0xE6, &[Field::Fixed(8)]),
    (0xFB, &[Field::Fixed(1)]),
    (0xFC, &[Field::Fixed(2)]),
    (0xFD, &[]),
    (0xFF, &[]),
];

/// A linear decoder. Only successful reads advance its position.
pub struct Decoder<'a> {
    bytes: &'a [u8],
    profile: Profile,
    pc: usize,
    error: Option<DecodeError>,
}

impl<'a> Decoder<'a> {
    /// Start at byte zero of an already restored WS2 input.
    pub fn new(bytes: &'a [u8], profile: Profile) -> Self {
        Self {
            bytes,
            profile,
            pc: 0,
            error: None,
        }
    }

    /// Offset of the next record, the failed record, or exact end of input.
    pub fn position(&self) -> usize {
        self.pc
    }

    /// Read the next record. A failure is returned again on subsequent calls.
    pub fn next_instruction(&mut self) -> Result<Option<Instruction<'a>>, DecodeError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if self.pc == self.bytes.len() {
            return Ok(None);
        }

        let pc = self.pc;
        let opcode = self.bytes[pc];
        let operands_start = pc + 1;
        let next_pc = match record_end(self.bytes, operands_start, self.profile, opcode) {
            Ok(next_pc) => next_pc,
            Err(kind) => {
                let error = DecodeError::new(pc, opcode, kind, &self.bytes[pc..]);
                self.error = Some(error);
                return Err(error);
            }
        };
        self.pc = next_pc;
        Ok(Some(Instruction {
            pc,
            next_pc,
            opcode,
            operands: &self.bytes[operands_start..next_pc],
        }))
    }
}

fn record_end(
    bytes: &[u8],
    offset: usize,
    profile: Profile,
    opcode: u8,
) -> Result<usize, DecodeErrorKind> {
    let mut end = parameters_end(bytes, offset, profile, opcode)?;
    if profile == Profile::AdvHd19910Candidate && opcode == 0x0F {
        // The handler consumes choice entries after the descriptor's count byte.
        for _ in 0..bytes[offset] {
            end = fixed_end(bytes, end, 2)?;
            end = string_end(bytes, end)?;
            end = fixed_end(bytes, end, 3)?;
            let nested_offset = end;
            end = fixed_end(bytes, end, 1)?;
            let nested_opcode = bytes[nested_offset];
            // Only decode parameters: nested handlers are not invoked by this reader.
            end = parameters_end(bytes, end, profile, nested_opcode).map_err(|kind| {
                if kind == DecodeErrorKind::UnknownOpcode {
                    DecodeErrorKind::UnknownNestedOpcode {
                        offset: nested_offset,
                        opcode: nested_opcode,
                    }
                } else {
                    kind
                }
            })?;
        }
    }
    Ok(end)
}

fn parameters_end(
    bytes: &[u8],
    mut offset: usize,
    profile: Profile,
    opcode: u8,
) -> Result<usize, DecodeErrorKind> {
    let fields = profile
        .registry()
        .iter()
        .find_map(|&(code, fields)| (code == opcode).then_some(fields))
        .ok_or(DecodeErrorKind::UnknownOpcode)?;

    for &field in fields {
        offset = match field {
            Field::Fixed(width) => fixed_end(bytes, offset, width)?,
            Field::NulTerminated => string_end(bytes, offset)?,
            Field::CountedU16 => {
                let start = fixed_end(bytes, offset, 1)?;
                fixed_end(bytes, start, usize::from(bytes[offset]) * 2)?
            }
            Field::CountedStrings => {
                let mut end = fixed_end(bytes, offset, 1)?;
                for _ in 0..bytes[offset] {
                    end = string_end(bytes, end)?;
                }
                end
            }
        };
    }
    Ok(offset)
}

fn fixed_end(bytes: &[u8], offset: usize, needed: usize) -> Result<usize, DecodeErrorKind> {
    let remaining = bytes.len() - offset;
    if needed > remaining {
        return Err(DecodeErrorKind::Truncated {
            offset,
            needed,
            remaining,
        });
    }
    Ok(offset + needed)
}

fn string_end(bytes: &[u8], offset: usize) -> Result<usize, DecodeErrorKind> {
    bytes[offset..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|length| offset + length + 1)
        .ok_or(DecodeErrorKind::UnterminatedString { offset })
}

/// A complete record, with byte offsets relative to the restored WS2 input.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Instruction<'a> {
    pub pc: usize,
    pub next_pc: usize,
    pub opcode: u8,
    /// The original bytes after the opcode, including any NUL terminators.
    pub operands: &'a [u8],
}

impl fmt::Debug for Instruction<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Instruction")
            .field("pc", &self.pc)
            .field("next_pc", &self.next_pc)
            .field("opcode", &self.opcode)
            .field("operands_len", &self.operands.len())
            .finish()
    }
}

const MAX_ERROR_CONTEXT: usize = 8;

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct DecodeError {
    /// Start of the record that could not be decoded.
    pub pc: usize,
    pub opcode: Option<u8>,
    pub kind: DecodeErrorKind,
    context: [u8; MAX_ERROR_CONTEXT],
    context_len: usize,
}

impl DecodeError {
    fn new(pc: usize, opcode: u8, kind: DecodeErrorKind, record_prefix: &[u8]) -> Self {
        let mut context = [0; MAX_ERROR_CONTEXT];
        let context_len = record_prefix.len().min(MAX_ERROR_CONTEXT);
        context[..context_len].copy_from_slice(&record_prefix[..context_len]);
        Self {
            pc,
            opcode: Some(opcode),
            kind,
            context,
            context_len,
        }
    }

    /// At most eight bytes starting at `pc`, omitted from formatted errors.
    pub fn context(&self) -> &[u8] {
        &self.context[..self.context_len]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeErrorKind {
    UnknownOpcode,
    UnknownNestedOpcode {
        offset: usize,
        opcode: u8,
    },
    Truncated {
        offset: usize,
        needed: usize,
        remaining: usize,
    },
    UnterminatedString {
        offset: usize,
    },
}

impl fmt::Debug for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DecodeError")
            .field("pc", &self.pc)
            .field("opcode", &self.opcode)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "WS2 at 0x{:X}", self.pc)?;
        if let Some(opcode) = self.opcode {
            write!(formatter, ", opcode 0x{opcode:02X}")?;
        }
        match self.kind {
            DecodeErrorKind::UnknownOpcode => write!(formatter, ": unknown opcode"),
            DecodeErrorKind::UnknownNestedOpcode { offset, opcode } => write!(
                formatter,
                ": unknown nested opcode 0x{opcode:02X} at 0x{offset:X}"
            ),
            DecodeErrorKind::Truncated {
                offset,
                needed,
                remaining,
            } => write!(
                formatter,
                ": truncated field at 0x{offset:X} (need {needed} bytes, have {remaining})"
            ),
            DecodeErrorKind::UnterminatedString { offset } => {
                write!(formatter, ": unterminated string at 0x{offset:X}")
            }
        }
    }
}

impl Error for DecodeError {}

pub mod native_shake;

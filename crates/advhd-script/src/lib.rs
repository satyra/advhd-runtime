//! Read-only structural decoding of already restored WS2 bytes.

use std::{error::Error, fmt};

mod envelope;
pub use envelope::{Footer8Envelope, MissingFooter};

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
    (0x01, &[Field::Fixed(15)]),
    (0x04, &[Field::NulTerminated]),
    (0x05, &[]),
    (0x06, &[Field::Fixed(4)]),
    (0x07, &[Field::NulTerminated]),
    (0x0B, &[Field::Fixed(3)]),
    (0x13, &[]),
    (0x16, &[Field::Fixed(2)]),
    (
        0x1E,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(17)],
    ),
    (
        0x33,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(2)],
    ),
    (0x37, &[Field::NulTerminated]),
    (0x38, &[Field::NulTerminated, Field::Fixed(1)]),
    (0x46, &[Field::NulTerminated, Field::Fixed(19)]),
    (
        0x51,
        &[Field::NulTerminated, Field::NulTerminated, Field::Fixed(7)],
    ),
    (0x53, &[Field::NulTerminated, Field::NulTerminated]),
    (0x64, &[Field::Fixed(1)]),
    (0x65, &[Field::Fixed(12), Field::NulTerminated]),
    (0x6F, &[Field::NulTerminated]),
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
        let remaining = &bytes[offset..];
        let width = match field {
            Field::Fixed(needed) if needed > remaining.len() => {
                return Err(DecodeErrorKind::Truncated {
                    offset,
                    needed,
                    remaining: remaining.len(),
                });
            }
            Field::Fixed(needed) => needed,
            Field::NulTerminated => remaining
                .iter()
                .position(|&byte| byte == 0)
                .map(|index| index + 1)
                .ok_or(DecodeErrorKind::UnterminatedString { offset })?,
        };
        offset += width;
    }
    Ok(offset)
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

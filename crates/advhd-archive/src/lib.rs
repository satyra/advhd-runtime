//! Read-only index and payload access for WillV2 / Pulltop ARC.

mod parse;

use std::{borrow::Cow, error::Error, fmt};

/// Index-only view for random-access hosts. `bytes` must include the header and
/// complete index; payload ranges are checked against the actual source length.
/// Parsing does not read or allocate the potentially large payload area.
#[derive(Debug)]
pub struct WillV2Index<'a> {
    data_offset: usize,
    entries: Vec<ArcIndexEntry<'a>>,
}

impl<'a> WillV2Index<'a> {
    pub fn parse(bytes: &'a [u8], source_length: u64) -> Result<Self, ArcError> {
        parse::parse_index(bytes, source_length)
    }
    pub fn data_offset(&self) -> usize {
        self.data_offset
    }
    pub fn entries(&self) -> &[ArcIndexEntry<'a>] {
        &self.entries
    }
}

#[derive(Debug)]
pub struct ArcIndexEntry<'a> {
    name: String,
    raw_name: &'a [u8],
    payload_offset: usize,
    payload_size: usize,
}

impl ArcIndexEntry<'_> {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn raw_name(&self) -> &[u8] {
        self.raw_name
    }
    pub fn payload_offset(&self) -> usize {
        self.payload_offset
    }
    pub fn payload_size(&self) -> usize {
        self.payload_size
    }
}

#[derive(Debug)]
pub struct WillV2Archive<'a> {
    data_offset: usize,
    entries: Vec<ArcEntry<'a>>,
}

impl<'a> WillV2Archive<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ArcError> {
        parse::parse(bytes)
    }

    pub fn data_offset(&self) -> usize {
        self.data_offset
    }

    pub fn entries(&self) -> &[ArcEntry<'a>] {
        &self.entries
    }
}

#[derive(Debug)]
pub struct ArcEntry<'a> {
    name: String,
    raw_name: &'a [u8],
    payload_offset: usize,
    payload: &'a [u8],
}

impl<'a> ArcEntry<'a> {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// UTF-16LE name bytes before the terminating zero code unit.
    pub fn raw_name(&self) -> &'a [u8] {
        self.raw_name
    }

    pub fn payload_offset(&self) -> usize {
        self.payload_offset
    }

    pub fn raw_payload(&self) -> &'a [u8] {
        self.payload
    }

    pub fn payload(&self, transform: PayloadTransform) -> Cow<'a, [u8]> {
        match transform {
            PayloadTransform::Raw => Cow::Borrowed(self.payload),
            PayloadTransform::RotateRight2 => Cow::Owned(
                self.payload
                    .iter()
                    .map(|byte| byte.rotate_right(2))
                    .collect(),
            ),
        }
    }
}

/// The caller chooses how to interpret the bytes of each entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PayloadTransform {
    Raw,
    RotateRight2,
}

#[derive(Debug)]
pub struct ArcError {
    /// Absolute file offset where parsing failed.
    pub offset: usize,
    pub kind: ArcErrorKind,
}

#[derive(Debug)]
pub enum ArcErrorKind {
    TruncatedHeader,
    EmptyIndex,
    IndexOutOfBounds,
    TruncatedEntry,
    EmptyName,
    UnterminatedName,
    InvalidUtf16 { raw_name: Vec<u8> },
    IndexSizeMismatch,
    PayloadOutOfBounds,
}

impl fmt::Display for ArcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match &self.kind {
            ArcErrorKind::TruncatedHeader => "truncated header",
            ArcErrorKind::EmptyIndex => "entry count must be positive",
            ArcErrorKind::IndexOutOfBounds => "index extends beyond input",
            ArcErrorKind::TruncatedEntry => "truncated entry header",
            ArcErrorKind::EmptyName => "entry name must not be empty",
            ArcErrorKind::UnterminatedName => "unterminated UTF-16LE entry name",
            ArcErrorKind::InvalidUtf16 { .. } => "invalid UTF-16LE entry name",
            ArcErrorKind::IndexSizeMismatch => "entries do not fill the declared index",
            ArcErrorKind::PayloadOutOfBounds => "entry payload extends beyond input",
        };
        write!(formatter, "WillV2 ARC at 0x{:X}: {message}", self.offset)
    }
}

impl Error for ArcError {}

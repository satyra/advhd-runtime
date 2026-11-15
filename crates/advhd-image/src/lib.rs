//! Read-only PNAP metadata, embedded image bytes, and raw PNG pixel decoding.

mod character;
mod parse;
pub use character::{CharacterImageError, CharacterPartCache};
mod png_decode;

pub use png_decode::{
    decode_embedded_png_rgba8, decode_png_rgba8, DecodedImage, PngDecodeError, PngDecodeLimits,
};

use std::{error::Error, fmt};

#[derive(Debug)]
pub struct Pna<'a> {
    unknown_header: &'a [u8; 12],
    data_offset: usize,
    records: Vec<PnaRecord<'a>>,
    trailing_bytes: &'a [u8],
}

impl<'a> Pna<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, PnaError> {
        parse::parse(bytes)
    }

    pub fn unknown_header(&self) -> &'a [u8; 12] {
        self.unknown_header
    }

    /// Canvas extent read by native 1.9.9.10 resource constructor 0x4D8090.
    pub fn canvas_size(&self) -> (u32, u32) {
        (
            u32::from_le_bytes(self.unknown_header[4..8].try_into().unwrap()),
            u32::from_le_bytes(self.unknown_header[8..12].try_into().unwrap()),
        )
    }

    pub fn data_offset(&self) -> usize {
        self.data_offset
    }

    /// Records in file order, including records with zero-length payloads.
    pub fn records(&self) -> &[PnaRecord<'a>] {
        &self.records
    }

    pub fn trailing_bytes(&self) -> &'a [u8] {
        self.trailing_bytes
    }
}

#[derive(Debug)]
pub struct PnaRecord<'a> {
    raw_record: &'a [u8; 40],
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    payload_offset: usize,
    payload: &'a [u8],
}

impl<'a> PnaRecord<'a> {
    /// Complete table record, including bytes whose meaning is unknown.
    pub fn raw_record(&self) -> &'a [u8; 40] {
        self.raw_record
    }

    pub fn x(&self) -> i32 {
        self.x
    }

    pub fn y(&self) -> i32 {
        self.y
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn payload_offset(&self) -> usize {
        self.payload_offset
    }

    pub fn payload(&self) -> &'a [u8] {
        self.payload
    }
}

#[derive(Debug)]
pub struct PnaError {
    /// Absolute file offset where parsing failed.
    pub offset: usize,
    pub kind: PnaErrorKind,
}

#[derive(Debug)]
pub enum PnaErrorKind {
    TruncatedHeader,
    InvalidMagic,
    TableOutOfBounds,
    PayloadOutOfBounds,
}

impl fmt::Display for PnaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.kind {
            PnaErrorKind::TruncatedHeader => "truncated header",
            PnaErrorKind::InvalidMagic => "expected PNAP magic",
            PnaErrorKind::TableOutOfBounds => "record table extends beyond input",
            PnaErrorKind::PayloadOutOfBounds => "record payload extends beyond input",
        };
        write!(formatter, "PNAP at 0x{:X}: {message}", self.offset)
    }
}

impl Error for PnaError {}

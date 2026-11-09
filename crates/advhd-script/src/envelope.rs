use std::{error::Error, fmt};

/// Explicit candidate envelope for untransformed WS2 archive payloads.
/// This does not detect an engine version or validate instructions.
pub struct Footer8Envelope<'a> {
    pub encoded_body: &'a [u8],
    pub raw_footer: &'a [u8; 8],
}

impl<'a> Footer8Envelope<'a> {
    pub fn split_raw(bytes: &'a [u8]) -> Result<Self, MissingFooter> {
        let body_len = bytes.len().checked_sub(8).ok_or(MissingFooter {
            input_len: bytes.len(),
        })?;
        let (encoded_body, footer) = bytes.split_at(body_len);
        Ok(Self {
            encoded_body,
            raw_footer: footer.try_into().expect("split leaves exactly eight bytes"),
        })
    }

    /// Original little-endian words. Their engine meaning is unknown.
    pub fn footer_words_le(&self) -> [u32; 2] {
        let b = self.raw_footer;
        [
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        ]
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct MissingFooter {
    pub input_len: usize,
}

impl fmt::Display for MissingFooter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "WS2 candidate footer needs 8 bytes, input has {}",
            self.input_len
        )
    }
}

impl Error for MissingFooter {}

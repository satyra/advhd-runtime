use flate2::{Decompress, FlushDecompress, Status};
use png::{
    BitDepth, ColorType, DecodeOptions, Decoder, DecodingError, Info, Limits, Transformations,
};
use std::{collections::TryReserveError, error::Error, fmt, io::Cursor};

const DEFAULT_LIMIT_BYTES: usize = 64 * 1024 * 1024;
const RGBA_BYTES_PER_PIXEL: usize = 4;

/// Byte budgets for one PNG decode. These do not bound total process memory.
#[derive(Clone, Copy, Debug)]
pub struct PngDecodeLimits {
    /// Maximum length of the supplied PNG slice.
    pub max_input_bytes: usize,
    /// Maximum length of the returned RGBA8 pixel buffer.
    pub max_output_bytes: usize,
    /// Best-effort budget for allocations tracked by the PNG decoder.
    pub max_decoder_bytes: usize,
}

impl Default for PngDecodeLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: DEFAULT_LIMIT_BYTES,
            max_output_bytes: DEFAULT_LIMIT_BYTES,
            max_decoder_bytes: DEFAULT_LIMIT_BYTES,
        }
    }
}

/// Raw PNG samples expanded to RGBA8, without color or alpha correction.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DecodedImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

impl<'de> serde::Deserialize<'de> for DecodedImage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Stored {
            width: u32,
            height: u32,
            #[serde(deserialize_with = "deserialize_rgba_bytes")]
            rgba: Vec<u8>,
        }
        let image = <Stored as serde::Deserialize>::deserialize(deserializer)?;
        let expected = u64::from(image.width) * u64::from(image.height);
        if image.width == 0
            || image.height == 0
            || expected > (DEFAULT_LIMIT_BYTES / 4) as u64
            || expected * 4 != image.rgba.len() as u64
        {
            return Err(serde::de::Error::custom(
                "snapshot image dimensions/payload mismatch",
            ));
        }
        Ok(Self {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        })
    }
}

fn deserialize_rgba_bytes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<u8>, D::Error> {
    struct RgbaBytes;

    impl<'de> serde::de::Visitor<'de> for RgbaBytes {
        type Value = Vec<u8>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("RGBA bytes")
        }

        fn visit_byte_buf<E: serde::de::Error>(self, bytes: Vec<u8>) -> Result<Self::Value, E> {
            Ok(bytes)
        }

        fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
            Ok(bytes.to_vec())
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            let mut bytes = Vec::new();
            while let Some(byte) = sequence.next_element()? {
                bytes.push(byte);
            }
            Ok(bytes)
        }
    }

    // Bincode's fixed-integer Vec<u8> layout is the same length plus payload
    // as a byte buffer. Keep the existing serializer and copy the payload in
    // one operation instead of deserializing every pixel channel separately.
    deserializer.deserialize_byte_buf(RgbaBytes)
}

impl DecodedImage {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Packed R, G, B, A bytes in row order, starting with the top row.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

#[derive(Debug)]
pub enum PngDecodeError {
    InputLimitExceeded {
        size: usize,
        limit: usize,
    },
    OutputLimitExceeded {
        size: usize,
        limit: usize,
    },
    OutputSizeOverflow,
    OutputAllocationFailed(TryReserveError),
    DecoderLimitExceeded,
    UnsupportedBitDepth,
    AnimatedPng,
    TrailingData,
    InvalidPng {
        source: Box<dyn Error + Send + Sync>,
    },
}

impl fmt::Display for PngDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputLimitExceeded { size, limit } => {
                write!(
                    formatter,
                    "PNG input of {size} bytes exceeds the {limit}-byte limit"
                )
            }
            Self::OutputLimitExceeded { size, limit } => {
                write!(
                    formatter,
                    "PNG RGBA8 output of {size} bytes exceeds the {limit}-byte limit"
                )
            }
            Self::OutputSizeOverflow => {
                formatter.write_str("PNG RGBA8 output size is not representable")
            }
            Self::OutputAllocationFailed(source) => {
                write!(formatter, "could not allocate PNG RGBA8 output: {source}")
            }
            Self::DecoderLimitExceeded => {
                formatter.write_str("PNG decoder resource limit exceeded")
            }
            Self::UnsupportedBitDepth => formatter.write_str("16-bit PNG samples are unsupported"),
            Self::AnimatedPng => formatter.write_str("animated PNG is unsupported"),
            Self::TrailingData => formatter.write_str("unexpected bytes after PNG IEND"),
            Self::InvalidPng { source } => write!(formatter, "invalid PNG: {source}"),
        }
    }
}

impl Error for PngDecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::OutputAllocationFailed(source) => Some(source),
            Self::InvalidPng { source } => Some(source.as_ref()),
            _ => None,
        }
    }
}

impl From<DecodingError> for PngDecodeError {
    fn from(source: DecodingError) -> Self {
        match source {
            DecodingError::LimitsExceeded => Self::DecoderLimitExceeded,
            _ => Self::InvalidPng {
                source: Box::new(source),
            },
        }
    }
}

/// Decode one complete static PNG to raw RGBA8 samples.
///
/// The result does not apply PNG color metadata, alpha premultiplication, or
/// any PNAP-specific interpretation. 16-bit PNG, APNG, and bytes after IEND
/// are rejected.
pub fn decode_png_rgba8(
    bytes: &[u8],
    limits: PngDecodeLimits,
) -> Result<DecodedImage, PngDecodeError> {
    let (image, trailing_bytes) = decode_embedded_png_rgba8(bytes, limits)?;
    if !trailing_bytes.is_empty() {
        return Err(PngDecodeError::TrailingData);
    }
    Ok(image)
}

/// Decode a static PNG at the start of an embedded payload.
///
/// Returns raw RGBA8 samples and the original bytes following the PNG's IEND.
/// The input limit applies to the entire slice, including the trailing bytes.
pub fn decode_embedded_png_rgba8(
    bytes: &[u8],
    limits: PngDecodeLimits,
) -> Result<(DecodedImage, &[u8]), PngDecodeError> {
    if bytes.len() > limits.max_input_bytes {
        return Err(PngDecodeError::InputLimitExceeded {
            size: bytes.len(),
            limit: limits.max_input_bytes,
        });
    }

    let mut cursor = Cursor::new(bytes);
    let mut options = DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = Decoder::new_with_options(&mut cursor, options);
    decoder.set_limits(Limits {
        bytes: limits.max_decoder_bytes,
    });
    decoder.set_transformations(Transformations::EXPAND);

    let header = decoder.read_header_info()?;
    if header.bit_depth == BitDepth::Sixteen {
        return Err(PngDecodeError::UnsupportedBitDepth);
    }
    let (width, height) = header.size();
    let output_size = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(RGBA_BYTES_PER_PIXEL as u64))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|&bytes| bytes <= isize::MAX as usize)
        .ok_or(PngDecodeError::OutputSizeOverflow)?;
    if output_size > limits.max_output_bytes {
        return Err(PngDecodeError::OutputLimitExceeded {
            size: output_size,
            limit: limits.max_output_bytes,
        });
    }

    let mut reader = decoder.read_info()?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err(PngDecodeError::AnimatedPng);
    }

    let mut rgba = Vec::new();
    rgba.try_reserve_exact(output_size)
        .map_err(PngDecodeError::OutputAllocationFailed)?;
    rgba.resize(output_size, 0);
    let frame = reader.next_frame(&mut rgba)?;
    reader.finish()?;
    if reader.info().frame_control.is_some() {
        return Err(PngDecodeError::AnimatedPng);
    }
    let expected_filtered_size = filtered_size(reader.info());
    drop(reader);
    let (png_bytes, trailing_bytes) = bytes.split_at(cursor.position() as usize);
    validate_idat_stream(png_bytes, expected_filtered_size)?;

    expand_to_rgba8(&mut rgba, frame.color_type);
    Ok((
        DecodedImage {
            width,
            height,
            rgba,
        },
        trailing_bytes,
    ))
}

fn filtered_size(info: &Info<'_>) -> u64 {
    if !info.interlaced {
        return info.raw_row_length() as u64 * u64::from(info.height);
    }

    // Each Adam7 pass uses a distinct set of pixels. Each nonempty pass row
    // begins with a filter byte, which raw_row_length_from_width includes.
    const PASSES: [(u32, u32, u32, u32); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    PASSES
        .into_iter()
        .map(|(x, y, step_x, step_y)| {
            let columns = info.width.saturating_sub(x).div_ceil(step_x);
            let rows = info.height.saturating_sub(y).div_ceil(step_y);
            if columns == 0 {
                0
            } else {
                info.raw_row_length_from_width(columns) as u64 * u64::from(rows)
            }
        })
        .sum()
}

fn validate_idat_stream(bytes: &[u8], expected_filtered_size: u64) -> Result<(), PngDecodeError> {
    // png can finish the frame after producing all its rows without consuming
    // a zlib checksum that falls in a later IDAT. Require a complete stream.
    let mut inflater = Decompress::new(true);
    let mut scratch = [0; 8192];
    let mut complete = false;
    let end_of_input = std::iter::once(&[][..]);
    for mut input in validated_idat_payloads(bytes).chain(end_of_input) {
        // The final empty slice lets the inflater drain any pending output.
        let at_end = input.is_empty();
        while !input.is_empty() || (at_end && !complete) {
            if complete {
                return Err(invalid_idat("extra bytes after the IDAT zlib stream"));
            }
            let previous_in = inflater.total_in();
            let previous_out = inflater.total_out();
            let status = inflater
                .decompress(input, &mut scratch, FlushDecompress::None)
                .map_err(|source| PngDecodeError::InvalidPng {
                    source: Box::new(source),
                })?;
            let consumed = (inflater.total_in() - previous_in) as usize;
            input = &input[consumed..];
            if inflater.total_out() > expected_filtered_size {
                return Err(invalid_idat("too many decompressed IDAT bytes"));
            }
            complete = status == Status::StreamEnd;
            if !complete && consumed == 0 && inflater.total_out() == previous_out {
                return Err(invalid_idat("incomplete IDAT zlib stream"));
            }
        }
    }
    if inflater.total_out() != expected_filtered_size {
        return Err(invalid_idat("incorrect decompressed IDAT size"));
    }
    Ok(())
}

fn invalid_idat(message: &'static str) -> PngDecodeError {
    PngDecodeError::InvalidPng {
        source: message.into(),
    }
}

fn validated_idat_payloads(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    // The PNG reader has already checked chunk ranges and CRCs through IEND.
    let mut chunks = &bytes[8..];
    std::iter::from_fn(move || {
        while !chunks.is_empty() {
            let length = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
            let (chunk, rest) = chunks.split_at(12 + length);
            chunks = rest;
            if length != 0 && &chunk[4..8] == b"IDAT" {
                return Some(&chunk[8..8 + length]);
            }
        }
        None
    })
}

fn expand_to_rgba8(rgba: &mut [u8], color: ColorType) {
    if color == ColorType::Rgba {
        return;
    }
    let channels = color.samples();
    // The packed decoded samples occupy the front of the RGBA buffer. Expand
    // from the end so writes never overwrite pixels we still need to read.
    for index in (0..rgba.len() / RGBA_BYTES_PER_PIXEL).rev() {
        let source = index * channels;
        let pixel = match color {
            ColorType::Rgb => [rgba[source], rgba[source + 1], rgba[source + 2], 255],
            ColorType::Grayscale => [rgba[source], rgba[source], rgba[source], 255],
            ColorType::GrayscaleAlpha => {
                [rgba[source], rgba[source], rgba[source], rgba[source + 1]]
            }
            ColorType::Rgba | ColorType::Indexed => unreachable!("expected expanded PNG samples"),
        };
        let target = index * RGBA_BYTES_PER_PIXEL;
        rgba[target..target + RGBA_BYTES_PER_PIXEL].copy_from_slice(&pixel);
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::{DecodedImage, DEFAULT_LIMIT_BYTES};
    use bincode::Options;

    #[derive(serde::Serialize, serde::Deserialize)]
    struct LegacyImage {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    }

    fn codec() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .reject_trailing_bytes()
    }

    #[test]
    fn legacy_vec_encoding_decodes_and_stays_identical() {
        let legacy = LegacyImage {
            width: 1280,
            height: 720,
            rgba: (0..1280 * 720 * 4)
                .map(|index| (index % 251) as u8)
                .collect(),
        };
        let bytes = codec().serialize(&legacy).unwrap();
        let image: DecodedImage = codec().deserialize(&bytes).unwrap();
        assert_eq!(image.width, legacy.width);
        assert_eq!(image.height, legacy.height);
        assert_eq!(image.rgba, legacy.rgba);
        assert_eq!(codec().serialize(&image).unwrap(), bytes);
        let roundtrip: LegacyImage = codec()
            .deserialize(&codec().serialize(&image).unwrap())
            .unwrap();
        assert_eq!(roundtrip.rgba, legacy.rgba);
    }

    #[test]
    fn snapshot_rejects_truncation_and_invalid_dimensions() {
        let valid = codec()
            .serialize(&LegacyImage {
                width: 1,
                height: 1,
                rgba: vec![1, 2, 3, 4],
            })
            .unwrap();
        for length in 0..valid.len() {
            assert!(codec()
                .deserialize::<DecodedImage>(&valid[..length])
                .is_err());
        }
        for (width, height, rgba) in [
            (0, 1, vec![]),
            (1, 0, vec![]),
            (1, 1, vec![1, 2, 3]),
            (1, 1, vec![1, 2, 3, 4, 5]),
            ((DEFAULT_LIMIT_BYTES / 4 + 1) as u32, 1, vec![]),
            (u32::MAX, u32::MAX, vec![]),
        ] {
            let bytes = codec()
                .serialize(&LegacyImage {
                    width,
                    height,
                    rgba,
                })
                .unwrap();
            assert!(codec().deserialize::<DecodedImage>(&bytes).is_err());
        }
        let mut trailing = valid;
        trailing.push(0);
        assert!(codec().deserialize::<DecodedImage>(&trailing).is_err());
    }
}

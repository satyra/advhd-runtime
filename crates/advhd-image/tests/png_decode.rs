use advhd_image::{decode_embedded_png_rgba8, decode_png_rgba8, PngDecodeError, PngDecodeLimits};
use png::{BitDepth, ColorType, Encoder};

#[allow(clippy::too_many_arguments)]
fn encode(
    width: u32,
    height: u32,
    color: ColorType,
    depth: BitDepth,
    pixels: &[u8],
    palette: Option<&[u8]>,
    transparency: Option<&[u8]>,
    animated: bool,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(palette) = palette {
            encoder.set_palette(palette.to_vec());
        }
        if let Some(transparency) = transparency {
            encoder.set_trns(transparency.to_vec());
        }
        if animated {
            encoder.set_animated(1, 0).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
    }
    bytes
}

fn rgba(bytes: &[u8]) -> Vec<u8> {
    decode_png_rgba8(bytes, PngDecodeLimits::default())
        .unwrap()
        .rgba()
        .to_vec()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0_u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

fn chunks(bytes: &[u8]) -> Vec<(usize, usize, [u8; 4])> {
    let mut result = Vec::new();
    let mut offset = 8;
    while offset < bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = bytes[offset + 4..offset + 8].try_into().unwrap();
        let crc_offset = offset + 8 + length;
        result.push((offset, crc_offset, kind));
        offset = crc_offset + 4;
    }
    result
}

fn append_chunk(bytes: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    bytes.extend_from_slice(&(data.len() as u32).to_be_bytes());
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(data);
    let crc_offset = bytes.len() - data.len() - 4;
    bytes.extend_from_slice(&crc32(&bytes[crc_offset..]).to_be_bytes());
}

fn append_text_before_iend(bytes: &[u8]) -> Vec<u8> {
    let end = chunks(bytes)
        .into_iter()
        .find(|(_, _, kind)| kind == b"IEND")
        .unwrap()
        .0;
    let mut result = bytes[..end].to_vec();
    append_chunk(&mut result, b"tEXt", b"key\0value");
    result.extend_from_slice(&bytes[end..]);
    result
}

fn replace_idat(bytes: &[u8], pieces: &[&[u8]]) -> Vec<u8> {
    let mut result = bytes[..8].to_vec();
    let mut replaced = false;
    for (offset, crc_offset, kind) in chunks(bytes) {
        if &kind == b"IDAT" && !replaced {
            for piece in pieces {
                append_chunk(&mut result, b"IDAT", piece);
            }
            replaced = true;
        } else if &kind != b"IDAT" {
            result.extend_from_slice(&bytes[offset..crc_offset + 4]);
        } else {
            continue;
        }
    }
    result
}

fn idat_data(bytes: &[u8]) -> Vec<u8> {
    chunks(bytes)
        .into_iter()
        .filter(|(_, _, kind)| kind == b"IDAT")
        .flat_map(|(offset, _, _)| {
            let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
            bytes[offset + 8..offset + 8 + length].iter().copied()
        })
        .collect()
}

#[test]
fn decodes_rgba_channels_exactly() {
    let source = [0x12, 0x34, 0x56, 0, 0x9a, 0xbc, 0xde, 0xf0];
    let png = encode(
        2,
        1,
        ColorType::Rgba,
        BitDepth::Eight,
        &source,
        None,
        None,
        false,
    );
    assert_eq!(rgba(&png), source);
}

#[test]
fn expands_rgb_and_grayscale_to_rgba() {
    let rgb = encode(
        2,
        1,
        ColorType::Rgb,
        BitDepth::Eight,
        &[1, 2, 3, 250, 128, 0],
        None,
        None,
        false,
    );
    assert_eq!(rgba(&rgb), [1, 2, 3, 255, 250, 128, 0, 255]);

    let gray = encode(
        2,
        1,
        ColorType::Grayscale,
        BitDepth::Eight,
        &[0, 127],
        None,
        None,
        false,
    );
    assert_eq!(rgba(&gray), [0, 0, 0, 255, 127, 127, 127, 255]);
}

#[test]
fn applies_grayscale_and_palette_transparency() {
    // Grayscale tRNS stores the transparent sample as a 16-bit big-endian value.
    let gray = encode(
        2,
        1,
        ColorType::Grayscale,
        BitDepth::Eight,
        &[0, 7],
        None,
        Some(&[0, 0]),
        false,
    );
    assert_eq!(rgba(&gray), [0, 0, 0, 0, 7, 7, 7, 255]);

    let palette = encode(
        2,
        1,
        ColorType::Indexed,
        BitDepth::Eight,
        &[0, 1],
        Some(&[255, 0, 5, 0, 20, 255]),
        Some(&[0, 91]),
        false,
    );
    assert_eq!(rgba(&palette), [255, 0, 5, 0, 0, 20, 255, 91]);
}

#[test]
fn rejects_truncation_crc_corruption_and_limits() {
    let valid = encode(
        1,
        1,
        ColorType::Rgba,
        BitDepth::Eight,
        &[1, 2, 3, 4],
        None,
        None,
        false,
    );
    assert!(decode_png_rgba8(&valid[..valid.len() - 1], PngDecodeLimits::default()).is_err());

    let mut bad_idat_crc = valid.clone();
    let (_, crc_offset, _) = chunks(&bad_idat_crc)
        .into_iter()
        .find(|(_, _, kind)| kind == b"IDAT")
        .unwrap();
    bad_idat_crc[crc_offset] ^= 1;
    assert!(matches!(
        decode_png_rgba8(&bad_idat_crc, PngDecodeLimits::default()),
        Err(PngDecodeError::InvalidPng { .. })
    ));

    let valid_text = append_text_before_iend(&valid);
    assert!(decode_png_rgba8(&valid_text, PngDecodeLimits::default()).is_ok());
    let mut bad_text_crc = valid_text;
    let (_, crc_offset, _) = chunks(&bad_text_crc)
        .into_iter()
        .find(|(_, _, kind)| kind == b"tEXt")
        .unwrap();
    bad_text_crc[crc_offset] ^= 1;
    assert!(matches!(
        decode_png_rgba8(&bad_text_crc, PngDecodeLimits::default()),
        Err(PngDecodeError::InvalidPng { .. })
    ));

    let compressed = idat_data(&valid);
    let split = compressed.len() - 4;
    let split_adler = replace_idat(&valid, &[&compressed[..split], &compressed[split..]]);
    assert!(decode_png_rgba8(&split_adler, PngDecodeLimits::default()).is_ok());

    let mut missing_adler = compressed.clone();
    missing_adler.truncate(missing_adler.len() - 4);
    let missing_adler = replace_idat(&valid, &[&missing_adler]);
    assert!(matches!(
        decode_png_rgba8(&missing_adler, PngDecodeLimits::default()),
        Err(PngDecodeError::InvalidPng { .. })
    ));

    let mut bad_adler = compressed.clone();
    *bad_adler.last_mut().unwrap() ^= 1;
    let split = bad_adler.len() - 4;
    let bad_adler = replace_idat(&valid, &[&bad_adler[..split], &bad_adler[split..]]);
    assert!(matches!(
        decode_png_rgba8(&bad_adler, PngDecodeLimits::default()),
        Err(PngDecodeError::InvalidPng { .. })
    ));

    let mut compressed_tail = compressed;
    compressed_tail.push(0x5a);
    let compressed_tail = replace_idat(&valid, &[&compressed_tail]);
    assert!(matches!(
        decode_png_rgba8(&compressed_tail, PngDecodeLimits::default()),
        Err(PngDecodeError::InvalidPng { .. })
    ));

    let input_limited = PngDecodeLimits {
        max_input_bytes: valid.len() - 1,
        ..PngDecodeLimits::default()
    };
    assert!(matches!(
        decode_png_rgba8(&valid, input_limited),
        Err(PngDecodeError::InputLimitExceeded { .. })
    ));

    let output_limited = PngDecodeLimits {
        max_output_bytes: 3,
        ..PngDecodeLimits::default()
    };
    assert!(matches!(
        decode_png_rgba8(&valid, output_limited),
        Err(PngDecodeError::OutputLimitExceeded { .. })
    ));

    let decoder_limited = PngDecodeLimits {
        max_decoder_bytes: 1,
        ..PngDecodeLimits::default()
    };
    assert!(matches!(
        decode_png_rgba8(&valid, decoder_limited),
        Err(PngDecodeError::DecoderLimitExceeded)
    ));
}

#[test]
fn explicitly_rejects_sixteen_bit_and_animated_png() {
    let sixteen_bit = encode(
        1,
        1,
        ColorType::Grayscale,
        BitDepth::Sixteen,
        &[0x12, 0x34],
        None,
        None,
        false,
    );
    assert!(matches!(
        decode_png_rgba8(&sixteen_bit, PngDecodeLimits::default()),
        Err(PngDecodeError::UnsupportedBitDepth)
    ));

    let animated = encode(
        1,
        1,
        ColorType::Rgba,
        BitDepth::Eight,
        &[1, 2, 3, 4],
        None,
        None,
        true,
    );
    assert!(matches!(
        decode_png_rgba8(&animated, PngDecodeLimits::default()),
        Err(PngDecodeError::AnimatedPng)
    ));

    let mut trailing = encode(
        1,
        1,
        ColorType::Rgba,
        BitDepth::Eight,
        &[1, 2, 3, 4],
        None,
        None,
        false,
    );
    trailing.extend_from_slice(b"tail");
    assert!(matches!(
        decode_png_rgba8(&trailing, PngDecodeLimits::default()),
        Err(PngDecodeError::TrailingData)
    ));
    let (embedded, trailing_bytes) =
        decode_embedded_png_rgba8(&trailing, PngDecodeLimits::default()).unwrap();
    assert_eq!(embedded.rgba(), [1, 2, 3, 4]);
    assert_eq!(trailing_bytes, b"tail");
}

#[test]
fn embedded_png_preserves_unknown_trailing_bytes() {
    let mut data = encode(
        1,
        1,
        ColorType::Rgba,
        BitDepth::Eight,
        &[10, 20, 30, 0],
        None,
        None,
        false,
    );
    data.extend_from_slice(&[0x54, 0, 0xff]);
    let (image, tail) = decode_embedded_png_rgba8(&data, PngDecodeLimits::default()).unwrap();
    assert_eq!(image.rgba(), &[10, 20, 30, 0]);
    assert_eq!(tail, &[0x54, 0, 0xff]);
    assert!(matches!(
        decode_png_rgba8(&data, PngDecodeLimits::default()),
        Err(PngDecodeError::TrailingData)
    ));
}

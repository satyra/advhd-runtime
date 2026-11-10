use crate::{ArcEntry, ArcError, ArcErrorKind, ArcIndexEntry, WillV2Archive, WillV2Index};

const HEADER_SIZE: usize = 8;
const MIN_ENTRY_SIZE: usize = 12; // size + relative offset + one UTF-16 unit + NUL

pub(super) fn parse(bytes: &[u8]) -> Result<WillV2Archive<'_>, ArcError> {
    let index = parse_index(bytes, bytes.len() as u64)?;
    Ok(WillV2Archive {
        data_offset: index.data_offset,
        entries: index
            .entries
            .into_iter()
            .map(|entry| ArcEntry {
                name: entry.name,
                raw_name: entry.raw_name,
                payload_offset: entry.payload_offset,
                payload: &bytes[entry.payload_offset..entry.payload_offset + entry.payload_size],
            })
            .collect(),
    })
}

pub(super) fn parse_index(bytes: &[u8], source_length: u64) -> Result<WillV2Index<'_>, ArcError> {
    if bytes.len() < HEADER_SIZE {
        return Err(error(bytes.len(), ArcErrorKind::TruncatedHeader));
    }

    let count = read_u32(bytes, 0)? as usize;
    let index_size = read_u32(bytes, 4)? as usize;
    if count == 0 {
        return Err(error(0, ArcErrorKind::EmptyIndex));
    }

    let index_end = HEADER_SIZE
        .checked_add(index_size)
        .ok_or_else(|| error(4, ArcErrorKind::IndexOutOfBounds))?;
    if index_end > bytes.len() || index_end as u64 > source_length {
        return Err(error(4, ArcErrorKind::IndexOutOfBounds));
    }

    // Bound allocation by the smallest structurally valid entry the index can hold.
    let available_index = index_end - HEADER_SIZE;
    if count > available_index / MIN_ENTRY_SIZE {
        return Err(error(0, ArcErrorKind::IndexOutOfBounds));
    }

    let mut entries = Vec::with_capacity(count);
    let mut cursor = HEADER_SIZE;
    for _ in 0..count {
        let entry_header_end = cursor
            .checked_add(8)
            .ok_or_else(|| error(cursor, ArcErrorKind::TruncatedEntry))?;
        if entry_header_end > index_end {
            return Err(error(cursor, ArcErrorKind::TruncatedEntry));
        }
        let size = read_u32(bytes, cursor)? as usize;
        let relative_offset_at = cursor
            .checked_add(4)
            .ok_or_else(|| error(cursor, ArcErrorKind::TruncatedEntry))?;
        let relative_offset = read_u32(bytes, relative_offset_at)? as usize;
        cursor = entry_header_end;

        let name_start = cursor;
        let mut units = Vec::new();
        loop {
            let unit_end = cursor
                .checked_add(2)
                .ok_or_else(|| error(cursor, ArcErrorKind::UnterminatedName))?;
            if unit_end > index_end {
                return Err(error(name_start, ArcErrorKind::UnterminatedName));
            }
            let unit = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]);
            cursor = unit_end;
            if unit == 0 {
                break;
            }
            units.push(unit);
        }

        let raw_name_end = cursor - 2;
        let raw_name = &bytes[name_start..raw_name_end];
        if raw_name.is_empty() {
            return Err(error(name_start, ArcErrorKind::EmptyName));
        }
        let name = String::from_utf16(&units).map_err(|_| {
            error(
                name_start,
                ArcErrorKind::InvalidUtf16 {
                    raw_name: raw_name.to_vec(),
                },
            )
        })?;

        let payload_offset = index_end
            .checked_add(relative_offset)
            .ok_or_else(|| error(cursor, ArcErrorKind::PayloadOutOfBounds))?;
        let payload_end = payload_offset
            .checked_add(size)
            .ok_or_else(|| error(payload_offset, ArcErrorKind::PayloadOutOfBounds))?;
        if payload_end as u64 > source_length {
            return Err(error(payload_offset, ArcErrorKind::PayloadOutOfBounds));
        }

        entries.push(ArcIndexEntry {
            name,
            raw_name,
            payload_offset,
            payload_size: size,
        });
    }

    if cursor != index_end {
        return Err(error(cursor, ArcErrorKind::IndexSizeMismatch));
    }

    Ok(WillV2Index {
        data_offset: index_end,
        entries,
    })
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ArcError> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| error(offset, ArcErrorKind::TruncatedHeader))?;
    let raw = bytes
        .get(offset..end)
        .ok_or_else(|| error(offset, ArcErrorKind::TruncatedHeader))?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn error(offset: usize, kind: ArcErrorKind) -> ArcError {
    ArcError { offset, kind }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn fixture() -> Vec<u8> {
        let mut index = Vec::new();
        push_u32(&mut index, 3);
        push_u32(&mut index, 0);
        index.extend_from_slice(&[b'a', 0, 0, 0]);
        push_u32(&mut index, 4);
        push_u32(&mut index, 3);
        index.extend_from_slice(&[0x2d, 0x4e, 0x87, 0x65, 0, 0]); // 中文
        let mut out = Vec::new();
        push_u32(&mut out, 2);
        push_u32(&mut out, index.len() as u32);
        out.extend_from_slice(&index);
        out.extend_from_slice(b"payload");
        out
    }

    fn named_fixture(names: [&[u8]; 2]) -> Vec<u8> {
        let mut index = Vec::new();
        for (i, name) in names.iter().enumerate() {
            push_u32(&mut index, 1);
            push_u32(&mut index, i as u32);
            index.extend_from_slice(name);
            index.extend_from_slice(&[0, 0]);
        }
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 2);
        push_u32(&mut bytes, index.len() as u32);
        bytes.extend_from_slice(&index);
        bytes.extend_from_slice(b"xy");
        bytes
    }

    #[test]
    fn parses_entries_with_offsets_and_utf16_names() {
        let bytes = fixture();
        let archive = parse(&bytes).unwrap();
        assert_eq!(archive.data_offset(), 8 + 12 + 14);
        assert_eq!(archive.entries().len(), 2);
        assert_eq!(archive.entries()[0].name(), "a");
        assert_eq!(archive.entries()[0].raw_payload(), b"pay");
        assert_eq!(archive.entries()[0].payload_offset(), archive.data_offset());
        assert_eq!(archive.entries()[1].name(), "中文");
        assert_eq!(archive.entries()[1].raw_payload(), b"load");
        assert_eq!(
            archive.entries()[1].payload_offset(),
            archive.data_offset() + 3
        );
    }

    #[test]
    fn empty_payload_and_raw_name_are_borrowed() {
        let mut bytes = fixture();
        bytes[8..12].copy_from_slice(&0_u32.to_le_bytes());
        let archive = parse(&bytes).unwrap();
        assert_eq!(archive.entries()[0].raw_name(), &[b'a', 0]);
        assert!(archive.entries()[0].raw_payload().is_empty());
    }

    #[test]
    fn rotate_right_two_is_applied_only_when_explicitly_requested() {
        let bytes = fixture();
        let archive = parse(&bytes).unwrap();
        assert_eq!(
            archive.entries()[0]
                .payload(crate::PayloadTransform::Raw)
                .as_ref(),
            b"pay"
        );
        assert_eq!(
            archive.entries()[0]
                .payload(crate::PayloadTransform::RotateRight2)
                .as_ref(),
            b"\x1c\x58\x5e"
        );
    }

    #[test]
    fn rejects_bad_utf16_and_preserves_original_bytes_in_error() {
        let mut bytes = fixture();
        // The second name is a lone high surrogate.
        let name = 8 + 12 + 8;
        bytes[name..name + 2].copy_from_slice(&[0x00, 0xd8]);
        let err = parse(&bytes).unwrap_err();
        match err.kind {
            ArcErrorKind::InvalidUtf16 { raw_name } => {
                assert_eq!(raw_name, [0x00, 0xd8, 0x87, 0x65]);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn rejects_empty_name_and_non_exact_index() {
        let mut empty_name = fixture();
        empty_name[16..18].copy_from_slice(&[0, 0]);
        assert!(matches!(
            parse(&empty_name).unwrap_err().kind,
            ArcErrorKind::EmptyName
        ));

        let mut extra = fixture();
        let index_size = u32::from_le_bytes(extra[4..8].try_into().unwrap()) + 2;
        extra[4..8].copy_from_slice(&index_size.to_le_bytes());
        extra.splice(8 + 26..8 + 26, [0, 0]);
        assert!(matches!(
            parse(&extra).unwrap_err().kind,
            ArcErrorKind::IndexSizeMismatch
        ));
    }

    #[test]
    fn rejects_unterminated_name_and_count_exceeding_index_capacity() {
        let mut unterminated = fixture();
        let terminator = 8 + 12 + 8 + 4;
        unterminated[terminator..terminator + 2].copy_from_slice(&[0x5a, 0x5a]);
        assert!(matches!(
            parse(&unterminated).unwrap_err().kind,
            ArcErrorKind::UnterminatedName
        ));

        let mut excessive = vec![0; 8 + 12];
        excessive[..4].copy_from_slice(&2_u32.to_le_bytes());
        excessive[4..8].copy_from_slice(&12_u32.to_le_bytes());
        assert!(matches!(
            parse(&excessive).unwrap_err().kind,
            ArcErrorKind::IndexOutOfBounds
        ));
    }

    #[test]
    fn duplicate_names_keep_file_order_and_surrogate_pairs_decode() {
        let duplicate = named_fixture([&[b'a', 0], &[b'a', 0]]);
        let archive = parse(&duplicate).unwrap();
        assert_eq!(archive.entries()[0].name(), "a");
        assert_eq!(archive.entries()[1].name(), "a");
        assert_eq!(archive.entries()[0].raw_payload(), b"x");
        assert_eq!(archive.entries()[1].raw_payload(), b"y");

        let mut index = Vec::new();
        push_u32(&mut index, 1);
        push_u32(&mut index, 0);
        index.extend_from_slice(&[0x3d, 0xd8, 0x00, 0xde, 0, 0]);
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 1);
        push_u32(&mut bytes, index.len() as u32);
        bytes.extend_from_slice(&index);
        bytes.push(b'z');
        assert_eq!(parse(&bytes).unwrap().entries()[0].name(), "😀");
    }

    #[test]
    fn rejects_count_not_supported_by_minimum_index_length() {
        let mut bytes = vec![0; 8];
        bytes[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        bytes[4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            parse(&bytes).unwrap_err().kind,
            ArcErrorKind::IndexOutOfBounds
        ));
    }

    #[test]
    fn rejects_payload_outside_input_and_wrong_relative_base_is_not_used() {
        let mut bytes = fixture();
        let second_entry = 8 + 12;
        bytes[second_entry + 4..second_entry + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            parse(&bytes).unwrap_err().kind,
            ArcErrorKind::PayloadOutOfBounds
        ));
    }

    #[test]
    fn every_fixture_truncation_returns_without_panicking() {
        let mut with_empty_payload = fixture();
        with_empty_payload[8..12].copy_from_slice(&0_u32.to_le_bytes());
        for bytes in [fixture(), with_empty_payload] {
            for end in 0..bytes.len() {
                assert!(parse(&bytes[..end]).is_err(), "accepted truncation {end}");
            }
        }
    }
}

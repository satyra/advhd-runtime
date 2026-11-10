use crate::{Pna, PnaError, PnaErrorKind, PnaRecord};

const HEADER_SIZE: usize = 20;
const RECORD_SIZE: usize = 40;

pub(super) fn parse(bytes: &[u8]) -> Result<Pna<'_>, PnaError> {
    if bytes.len() < HEADER_SIZE {
        return Err(error(bytes.len(), PnaErrorKind::TruncatedHeader));
    }
    if &bytes[..4] != b"PNAP" {
        return Err(error(0, PnaErrorKind::InvalidMagic));
    }
    let count = read_u32(bytes, 16)? as usize;
    let table_size = count
        .checked_mul(RECORD_SIZE)
        .ok_or_else(|| error(16, PnaErrorKind::TableOutOfBounds))?;
    let data_offset = HEADER_SIZE
        .checked_add(table_size)
        .ok_or_else(|| error(16, PnaErrorKind::TableOutOfBounds))?;
    if data_offset > bytes.len() {
        return Err(error(16, PnaErrorKind::TableOutOfBounds));
    }

    let mut records = Vec::with_capacity(count);
    let mut table_cursor = HEADER_SIZE;
    let mut payload_cursor = data_offset;
    for _ in 0..count {
        let record_end = table_cursor
            .checked_add(RECORD_SIZE)
            .ok_or_else(|| error(table_cursor, PnaErrorKind::TableOutOfBounds))?;
        let raw_record: &[u8; RECORD_SIZE] = bytes[table_cursor..record_end]
            .try_into()
            .expect("record bounds validated by table size");
        let length = u32::from_le_bytes([
            raw_record[36],
            raw_record[37],
            raw_record[38],
            raw_record[39],
        ]) as usize;
        let payload_end = payload_cursor
            .checked_add(length)
            .ok_or_else(|| error(payload_cursor, PnaErrorKind::PayloadOutOfBounds))?;
        if payload_end > bytes.len() {
            return Err(error(payload_cursor, PnaErrorKind::PayloadOutOfBounds));
        }
        records.push(PnaRecord {
            raw_record,
            x: read_i32(raw_record, 8),
            y: read_i32(raw_record, 12),
            width: read_u32(raw_record, 16)?,
            height: read_u32(raw_record, 20)?,
            payload_offset: payload_cursor,
            payload: &bytes[payload_cursor..payload_end],
        });
        payload_cursor = payload_end;
        table_cursor = record_end;
    }

    let unknown_header: &[u8; 12] = bytes[4..16].try_into().expect("header length validated");
    Ok(Pna {
        unknown_header,
        data_offset,
        records,
        trailing_bytes: &bytes[payload_cursor..],
    })
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, PnaError> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| error(offset, PnaErrorKind::TruncatedHeader))?;
    let raw = bytes
        .get(offset..end)
        .ok_or_else(|| error(offset, PnaErrorKind::TruncatedHeader))?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn error(offset: usize, kind: PnaErrorKind) -> PnaError {
    PnaError { offset, kind }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn fixture() -> Vec<u8> {
        let mut bytes = vec![0; HEADER_SIZE + RECORD_SIZE * 3];
        bytes[..4].copy_from_slice(b"PNAP");
        bytes[4..16].copy_from_slice(b"unknown head");
        put_u32(&mut bytes, 16, 3);
        let first = HEADER_SIZE;
        bytes[first..first + 8].copy_from_slice(b"first???");
        put_u32(&mut bytes, first + 8, (-12_i32) as u32);
        put_u32(&mut bytes, first + 12, 27);
        put_u32(&mut bytes, first + 16, 320);
        put_u32(&mut bytes, first + 20, 240);
        bytes[first + 24..first + 36].copy_from_slice(b"unknown rec!");
        put_u32(&mut bytes, first + 36, 2);

        let second = first + RECORD_SIZE;
        bytes[second..second + 8].copy_from_slice(b"empty!!!");
        put_u32(&mut bytes, second + 8, 0xffff_fffe);
        put_u32(&mut bytes, second + 12, (-3_i32) as u32);
        put_u32(&mut bytes, second + 16, 9);
        put_u32(&mut bytes, second + 20, 8);
        bytes[second + 24..second + 36].copy_from_slice(b"opaque data!");
        put_u32(&mut bytes, second + 36, 0);

        let third = second + RECORD_SIZE;
        bytes[third..third + 8].copy_from_slice(b"third???");
        put_u32(&mut bytes, third + 8, 4);
        put_u32(&mut bytes, third + 12, 5);
        put_u32(&mut bytes, third + 16, 1);
        put_u32(&mut bytes, third + 20, 1);
        put_u32(&mut bytes, third + 36, 1);
        bytes.extend_from_slice(b"abcTAIL");
        bytes
    }

    #[test]
    fn canvas_dimensions_follow_native_header_offsets() {
        let mut bytes = fixture();
        put_u32(&mut bytes, 4, 188);
        put_u32(&mut bytes, 8, 1280);
        put_u32(&mut bytes, 12, 720);
        assert_eq!(parse(&bytes).unwrap().canvas_size(), (1280, 720));
    }

    #[test]
    fn parses_records_preserving_order_unknown_fields_and_trailing_bytes() {
        let bytes = fixture();
        let pna = parse(&bytes).unwrap();
        assert_eq!(pna.unknown_header(), b"unknown head");
        assert_eq!(pna.data_offset(), HEADER_SIZE + 3 * RECORD_SIZE);
        assert_eq!(pna.records().len(), 3);
        let records = pna.records();
        assert_eq!((records[0].x(), records[0].y()), (-12, 27));
        assert_eq!((records[0].width(), records[0].height()), (320, 240));
        assert_eq!(records[0].payload(), b"ab");
        assert_eq!(records[1].payload(), b"");
        assert_eq!(records[1].payload_offset(), records[0].payload_offset() + 2);
        assert_eq!(records[1].x(), -2);
        assert_eq!(records[2].payload(), b"c");
        assert_eq!(records[2].payload_offset(), records[1].payload_offset());
        assert_eq!(pna.trailing_bytes(), b"TAIL");
        assert_eq!(records[0].raw_record()[..8], *b"first???");
        assert_eq!(records[0].raw_record()[24..36], *b"unknown rec!");
    }

    #[test]
    fn empty_pna_preserves_the_entire_unknown_header() {
        let mut bytes = vec![0; HEADER_SIZE];
        bytes[..4].copy_from_slice(b"PNAP");
        bytes[4..16].copy_from_slice(b"arbitrary!!!");
        assert_eq!(parse(&bytes).unwrap().unknown_header(), b"arbitrary!!!");
    }

    #[test]
    fn rejects_bad_magic_truncated_table_and_large_count() {
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            parse(&bytes).unwrap_err().kind,
            PnaErrorKind::InvalidMagic
        ));

        let mut short = fixture();
        short.truncate(HEADER_SIZE + RECORD_SIZE - 1);
        put_u32(&mut short, 16, 1);
        assert!(matches!(
            parse(&short).unwrap_err().kind,
            PnaErrorKind::TableOutOfBounds
        ));

        let mut huge = vec![0; HEADER_SIZE];
        huge[..4].copy_from_slice(b"PNAP");
        put_u32(&mut huge, 16, u32::MAX);
        assert!(matches!(
            parse(&huge).unwrap_err().kind,
            PnaErrorKind::TableOutOfBounds
        ));
    }

    #[test]
    fn rejects_payload_length_beyond_input() {
        let mut bytes = fixture();
        put_u32(&mut bytes, HEADER_SIZE + 36, u32::MAX);
        assert!(matches!(
            parse(&bytes).unwrap_err().kind,
            PnaErrorKind::PayloadOutOfBounds
        ));
    }

    #[test]
    fn every_fixture_truncation_returns_without_panicking() {
        let mut empty = [0; HEADER_SIZE];
        empty[..4].copy_from_slice(b"PNAP");
        empty[4..16].copy_from_slice(b"arbitrary!!!");
        let bytes = fixture();
        let payload_end = HEADER_SIZE + 3 * RECORD_SIZE + 3;
        for end in 0..payload_end {
            assert!(parse(&bytes[..end]).is_err(), "accepted truncation {end}");
        }
        for end in payload_end..=bytes.len() {
            let parsed = parse(&bytes[..end]).unwrap();
            assert_eq!(parsed.trailing_bytes().len(), end - payload_end);
        }
        for end in 0..empty.len() {
            assert!(
                parse(&empty[..end]).is_err(),
                "accepted empty-header truncation {end}"
            );
        }
    }
}

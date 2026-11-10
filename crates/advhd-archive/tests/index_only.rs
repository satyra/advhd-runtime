use advhd_archive::{ArcErrorKind, WillV2Archive, WillV2Index};

fn index(size: u32, offset: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [1u32, 12, size, offset] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([b'a', 0, 0, 0]);
    bytes
}

#[test]
fn index_only_validates_large_ranges_without_payload_allocation() {
    let bytes = index(17, 900_000_000);
    let parsed = WillV2Index::parse(&bytes, 900_000_037).unwrap();
    assert_eq!(parsed.data_offset(), 20);
    let entry = &parsed.entries()[0];
    assert_eq!(entry.payload_offset(), 900_000_020);
    assert_eq!(entry.payload_size(), 17);
    assert_eq!(entry.raw_name(), &[b'a', 0]);
    assert!(matches!(
        WillV2Index::parse(&bytes, 900_000_036).unwrap_err().kind,
        ArcErrorKind::PayloadOutOfBounds
    ));
    assert!(matches!(
        WillV2Archive::parse(&bytes).unwrap_err().kind,
        ArcErrorKind::PayloadOutOfBounds
    ));
}

#[test]
fn full_and_index_only_views_share_validation_and_offsets() {
    let mut bytes = index(3, 0);
    bytes.extend(b"abc");
    let full = WillV2Archive::parse(&bytes).unwrap();
    let metadata = WillV2Index::parse(&bytes[..20], bytes.len() as u64).unwrap();
    assert_eq!(full.entries()[0].name(), metadata.entries()[0].name());
    assert_eq!(
        full.entries()[0].payload_offset(),
        metadata.entries()[0].payload_offset()
    );
    assert_eq!(
        full.entries()[0].raw_payload().len(),
        metadata.entries()[0].payload_size()
    );
    for end in 0..20 {
        assert!(WillV2Index::parse(&bytes[..end], u64::MAX).is_err());
    }
    assert!(matches!(
        WillV2Index::parse(&bytes, 19).unwrap_err().kind,
        ArcErrorKind::IndexOutOfBounds
    ));
    bytes[16..18].copy_from_slice(&0xd800u16.to_le_bytes());
    assert!(matches!(
        WillV2Index::parse(&bytes, 23).unwrap_err().kind,
        ArcErrorKind::InvalidUtf16 { .. }
    ));
}

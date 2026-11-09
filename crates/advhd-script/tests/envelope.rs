use advhd_script::Footer8Envelope;

#[test]
fn splits_borrowed_raw_body_and_unrotated_little_endian_footer() {
    let bytes = [0x40, 0xFF, 0xFB, 0, 0, 0, 0x78, 0x56, 0x34, 0x12];
    let envelope = Footer8Envelope::split_raw(&bytes).unwrap();
    assert_eq!(envelope.encoded_body, &[0x40, 0xFF]);
    assert_eq!(envelope.footer_words_le(), [251, 0x12345678]);
    assert_eq!(envelope.encoded_body.as_ptr(), bytes.as_ptr());
    assert_eq!(envelope.raw_footer.as_ptr(), bytes[2..].as_ptr());
    assert_ne!(
        envelope.raw_footer[0].rotate_right(2),
        envelope.raw_footer[0]
    );
}

#[test]
fn rejects_every_short_footer_and_allows_only_structurally_empty_body() {
    let bytes = [0u8; 8];
    for size in 0..8 {
        let error = Footer8Envelope::split_raw(&bytes[..size]).err().unwrap();
        assert_eq!(error.input_len, size);
    }
    let envelope = Footer8Envelope::split_raw(&bytes).unwrap();
    assert!(envelope.encoded_body.is_empty());
    assert_eq!(envelope.raw_footer, &bytes);
}

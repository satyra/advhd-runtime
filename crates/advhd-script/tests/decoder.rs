use advhd_script::{DecodeErrorKind, Decoder, Profile};

fn decoder(bytes: &[u8]) -> Decoder<'_> {
    Decoder::new(bytes, Profile::DarthFly19Candidate)
}

#[test]
fn fourth_round_string_layouts_preserve_bytes_and_reject_unterminated_input() {
    for opcode in [0x37, 0x6F] {
        for payload in [vec![0], vec![0xFF, 0x80, 0]] {
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(&payload);
            bytes.push(0x05);
            let mut reader = decoder(&bytes);
            let item = reader.next_instruction().unwrap().unwrap();
            assert_eq!(item.operands, payload);
            assert_eq!(item.next_pc, payload.len() + 1);
            assert_eq!(reader.next_instruction().unwrap().unwrap().opcode, 0x05);
            assert_eq!(reader.next_instruction().unwrap(), None);
        }
        for bytes in [vec![opcode], vec![opcode, 0xFF]] {
            let mut reader = decoder(&bytes);
            let error = reader.next_instruction().unwrap_err();
            assert_eq!(
                error.kind,
                DecodeErrorKind::UnterminatedString { offset: 1 }
            );
            assert_eq!(reader.position(), 0);
            assert_eq!(reader.next_instruction(), Err(error));
        }
    }
}

#[test]
fn two_strings_and_single_byte_layouts_preserve_boundaries() {
    let mut reader = decoder(&[0x53, 0xFF, 0, 0, 0x64, 0x37, 0x05]);
    let item = reader.next_instruction().unwrap().unwrap();
    assert_eq!(
        (item.pc, item.next_pc, item.operands),
        (0, 4, &[0xFF, 0, 0][..])
    );
    let item = reader.next_instruction().unwrap().unwrap();
    assert_eq!((item.pc, item.next_pc, item.operands), (4, 6, &[0x37][..]));
    assert_eq!(reader.next_instruction().unwrap().unwrap().opcode, 0x05);
    assert_eq!(reader.next_instruction().unwrap(), None);
}

#[test]
fn third_round_layouts_reject_missing_fields_without_advancing() {
    for (bytes, offset) in [
        (&[0x53][..], 1),
        (&[0x53, b'a'][..], 1),
        (&[0x53, 0][..], 2),
        (&[0x53, 0, b'b'][..], 2),
    ] {
        let mut reader = decoder(bytes);
        let error = reader.next_instruction().unwrap_err();
        assert_eq!(error.kind, DecodeErrorKind::UnterminatedString { offset });
        assert_eq!(reader.position(), 0);
        assert_eq!(reader.next_instruction(), Err(error));
    }
    let mut reader = decoder(&[0x64]);
    let error = reader.next_instruction().unwrap_err();
    assert_eq!(
        error.kind,
        DecodeErrorKind::Truncated {
            offset: 1,
            needed: 1,
            remaining: 0
        }
    );
    assert_eq!(reader.position(), 0);
    assert_eq!(reader.next_instruction(), Err(error));
}

#[test]
fn added_layouts_preserve_operands_and_stop_at_the_next_unknown() {
    assert_eq!(
        Profile::DarthFly19Candidate
            .supported_opcodes()
            .collect::<Vec<_>>(),
        [0x04, 0x05, 0x0B, 0x16, 0x1E, 0x37, 0x38, 0x51, 0x53, 0x64, 0x6F, 0xFF]
    );
    let mut reader = decoder(&[0x16, 0xFF, 0x80, 0x38, 0xFE, 0, 0x53, 0x01, 2]);
    let first = reader.next_instruction().unwrap().unwrap();
    assert_eq!(
        (first.pc, first.next_pc, first.operands),
        (0, 3, &[0xFF, 0x80][..])
    );
    let second = reader.next_instruction().unwrap().unwrap();
    assert_eq!(
        (second.pc, second.next_pc, second.operands),
        (3, 7, &[0xFE, 0, 0x53][..])
    );
    let error = reader.next_instruction().unwrap_err();
    assert_eq!(
        (error.pc, error.opcode, error.kind),
        (7, Some(1), DecodeErrorKind::UnknownOpcode)
    );
    assert_eq!(reader.position(), 7);
}

#[test]
fn added_layouts_reject_all_incomplete_fields() {
    for bytes in [&[0x16][..], &[0x16, 1], &[0x38, 0], &[0x38, b'a', 0]] {
        let mut reader = decoder(bytes);
        let error = reader.next_instruction().unwrap_err();
        assert!(matches!(error.kind, DecodeErrorKind::Truncated { .. }));
        assert_eq!(reader.position(), 0);
        assert_eq!(reader.next_instruction(), Err(error));
    }
    for bytes in [&[0x38][..], &[0x38, b'a']] {
        assert_eq!(
            decoder(bytes).next_instruction().unwrap_err().kind,
            DecodeErrorKind::UnterminatedString { offset: 1 }
        );
    }
    let mut reader = decoder(&[0x38, 0, 0]);
    assert_eq!(
        reader.next_instruction().unwrap().unwrap().operands,
        &[0, 0]
    );
    assert_eq!(reader.next_instruction().unwrap(), None);
}

#[test]
fn registered_opcodes_consume_the_sample_backed_operands() {
    let bytes = [
        0x04, b'a', 0,    // NUL terminated field
        0x05, // no operands
        0x0B, 1, 2, 3, // fixed 3 bytes
        0x1E, b'b', 0, b'c', 0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 0x51,
        b'd', 0, b'e', 0, 21, 22, 23, 24, 25, 26, 27, 0xFF, 28, 29, 30, 31, 32, 33, 34, 35,
    ];
    let expected = [
        (0x04, 0, 3, &[b'a', 0][..]),
        (0x05, 3, 4, &[][..]),
        (0x0B, 4, 8, &[1, 2, 3][..]),
        (
            0x1E,
            8,
            30,
            &[
                b'b', 0, b'c', 0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
            ][..],
        ),
        (
            0x51,
            30,
            42,
            &[b'd', 0, b'e', 0, 21, 22, 23, 24, 25, 26, 27][..],
        ),
        (0xFF, 42, 51, &[28, 29, 30, 31, 32, 33, 34, 35][..]),
    ];
    let mut decoder = decoder(&bytes);
    for (opcode, pc, next_pc, operands) in expected {
        let instruction = decoder.next_instruction().unwrap().unwrap();
        assert_eq!(instruction.opcode, opcode);
        assert_eq!(instruction.pc, pc);
        assert_eq!(instruction.next_pc, next_pc);
        assert_eq!(instruction.operands, operands);
        assert_eq!(decoder.position(), next_pc);
    }
    assert_eq!(decoder.next_instruction().unwrap(), None);
    assert_eq!(decoder.position(), bytes.len());
}

#[test]
fn empty_input_and_opcode_ff_follow_cursor_end_semantics() {
    let mut empty = decoder(&[]);
    assert_eq!(empty.next_instruction().unwrap(), None);
    assert_eq!(empty.position(), 0);

    let mut records = decoder(&[0xFF, 1, 2, 3, 4, 5, 6, 7, 8, 0x05]);
    let instruction = records.next_instruction().unwrap().unwrap();
    assert_eq!(
        (instruction.opcode, instruction.pc, instruction.next_pc),
        (0xFF, 0, 9)
    );
    assert_eq!(instruction.operands, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let instruction = records.next_instruction().unwrap().unwrap();
    assert_eq!(
        (instruction.opcode, instruction.pc, instruction.next_pc),
        (0x05, 9, 10)
    );
    assert_eq!(records.next_instruction().unwrap(), None);
}

#[test]
fn empty_and_non_utf8_strings_are_kept_as_raw_bytes() {
    let mut decoder = decoder(&[0x04, 0, 0x04, 0xFF, 0]);
    let empty = decoder.next_instruction().unwrap().unwrap();
    assert_eq!(empty.operands, &[0]);
    let non_utf8 = decoder.next_instruction().unwrap().unwrap();
    assert_eq!(non_utf8.operands, &[0xFF, 0]);
    assert_eq!(decoder.next_instruction().unwrap(), None);
}

#[test]
fn second_string_without_nul_reports_its_field_offset() {
    let mut decoder = decoder(&[0x1E, b'a', 0, b'b']);
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(
        error.kind,
        DecodeErrorKind::UnterminatedString { offset: 3 }
    );
    assert_eq!(decoder.position(), 0);
    assert_eq!(decoder.next_instruction(), Err(error));
}

#[test]
fn every_short_fixed_tail_reports_the_full_field_width() {
    for (opcode, prefix, width) in [
        (0x1E, vec![0x1E, 0, 0], 17),
        (0x51, vec![0x51, 0, 0], 7),
        (0xFF, vec![0xFF], 8),
    ] {
        for remaining in 0..width {
            let mut bytes = prefix.clone();
            bytes.extend((0..remaining).map(|value| value as u8));
            let field_offset = bytes.len() - remaining;
            let mut decoder = decoder(&bytes);
            let error = decoder.next_instruction().unwrap_err();
            assert_eq!(error.opcode, Some(opcode));
            assert_eq!(
                error.kind,
                DecodeErrorKind::Truncated {
                    offset: field_offset,
                    needed: width,
                    remaining,
                }
            );
            assert_eq!(decoder.position(), 0);
        }
    }
}

#[test]
fn error_after_success_keeps_the_failed_record_pc() {
    let mut decoder = decoder(&[0x05, 0x14, 0xAA]);
    let instruction = decoder.next_instruction().unwrap().unwrap();
    assert_eq!((instruction.pc, instruction.next_pc), (0, 1));
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(error.pc, 1);
    assert_eq!(decoder.position(), 1);
    assert_eq!(decoder.next_instruction(), Err(error));
}

#[test]
fn unknown_opcode_is_sticky_and_keeps_bounded_context() {
    let mut decoder = decoder(&[0x14, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(error.pc, 0);
    assert_eq!(error.opcode, Some(0x14));
    assert_eq!(error.kind, DecodeErrorKind::UnknownOpcode);
    assert_eq!(error.context(), &[0x14, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(decoder.position(), 0);
    assert_eq!(decoder.next_instruction(), Err(error));
}

#[test]
fn fixed_width_truncation_is_sticky_without_advancing() {
    let mut decoder = decoder(&[0x0B, 1, 2]);
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(error.pc, 0);
    assert_eq!(error.opcode, Some(0x0B));
    assert_eq!(
        error.kind,
        DecodeErrorKind::Truncated {
            offset: 1,
            needed: 3,
            remaining: 2
        }
    );
    assert_eq!(decoder.position(), 0);
    assert_eq!(decoder.next_instruction(), Err(error));
}

#[test]
fn unterminated_string_is_sticky_without_advancing() {
    let mut decoder = decoder(&[0x04, b'x', b'y']);
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(error.pc, 0);
    assert_eq!(error.opcode, Some(0x04));
    assert_eq!(
        error.kind,
        DecodeErrorKind::UnterminatedString { offset: 1 }
    );
    assert_eq!(decoder.position(), 0);
    assert_eq!(decoder.next_instruction(), Err(error));
}

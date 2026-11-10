use advhd_script::{DecodeErrorKind, Decoder, Profile};

const NATIVE: Profile = Profile::AdvHd19910Candidate;

#[test]
fn native_registry_and_all_record_boundaries() {
    let records: &[&[u8]] = &[
        b"\x01abcdefghijklmno",
        b"\x04a\0",
        b"\x05",
        b"\x06\0\xFF\x07\x65",
        b"\x07label\0",
        b"\x0B\xFF\x13\x33",
        b"\x13",
        b"\x16\xFF\x13",
        b"\x1Ea\0b\0abcdefghijklmnopq",
        b"\x33a\0b\0\x01\x01",
        b"\x37*\0",
        b"\x38a\0\xFF",
        b"\x46a\0abcdefghijklmnopqrs",
        b"\x51a\0b\0abcdefg",
        b"\x53a\0b\0",
        b"\x64\xFF",
        b"\x65abcdefghijklname\0",
        b"\x6F@a\0",
        b"\xFF",
    ];
    assert_eq!(
        NATIVE.supported_opcodes().collect::<Vec<_>>(),
        vec![
            0x01, 0x04, 0x05, 0x06, 0x07, 0x0B, 0x13, 0x16, 0x1E, 0x33, 0x37, 0x38, 0x46, 0x51,
            0x53, 0x64, 0x65, 0x6F, 0xFF
        ]
    );
    let bytes = records.concat();
    let mut decoder = Decoder::new(&bytes, NATIVE);
    let mut pc = 0;
    for record in records {
        let instruction = decoder.next_instruction().unwrap().unwrap();
        assert_eq!(
            (instruction.pc, instruction.next_pc, instruction.opcode),
            (pc, pc + record.len(), record[0])
        );
        assert_eq!(instruction.operands, &record[1..]);
        pc += record.len();
    }
    assert!(decoder.next_instruction().unwrap().is_none());
    assert_eq!(decoder.position(), bytes.len());
}

#[test]
fn native_ff_is_a_record_not_physical_eof_and_legacy_is_unchanged() {
    let mut decoder = Decoder::new(&[0x13, 0xFF, 0x05], NATIVE);
    for opcode in [0x13, 0xFF, 0x05] {
        assert_eq!(decoder.next_instruction().unwrap().unwrap().opcode, opcode);
    }
    assert!(decoder.next_instruction().unwrap().is_none());
    let error = Decoder::new(&[0x13], Profile::DarthFly19Candidate)
        .next_instruction()
        .unwrap_err();
    assert_eq!(error.kind, DecodeErrorKind::UnknownOpcode);
    assert!(matches!(
        Decoder::new(&[0xFF], Profile::DarthFly19Candidate)
            .next_instruction()
            .unwrap_err()
            .kind,
        DecodeErrorKind::Truncated { .. }
    ));
}

#[test]
fn native_33_consumes_flags_before_reporting_next_unknown() {
    let mut decoder = Decoder::new(b"\x33a\0b\0\x01\x01\xFB", NATIVE);
    assert_eq!(decoder.next_instruction().unwrap().unwrap().next_pc, 7);
    let error = decoder.next_instruction().unwrap_err();
    assert_eq!(
        (error.pc, error.opcode, error.kind),
        (7, Some(0xFB), DecodeErrorKind::UnknownOpcode)
    );
    assert_eq!(decoder.next_instruction().unwrap_err(), error);
    assert_eq!(decoder.position(), 7);
}

#[test]
fn native_33_rejects_each_incomplete_field_without_advancing() {
    let cases: &[(&[u8], DecodeErrorKind)] = &[
        (b"\x33a", DecodeErrorKind::UnterminatedString { offset: 1 }),
        (
            b"\x33a\0b",
            DecodeErrorKind::UnterminatedString { offset: 3 },
        ),
        (
            b"\x33a\0b\0",
            DecodeErrorKind::Truncated {
                offset: 5,
                needed: 2,
                remaining: 0,
            },
        ),
        (
            b"\x33a\0b\0\x01",
            DecodeErrorKind::Truncated {
                offset: 5,
                needed: 2,
                remaining: 1,
            },
        ),
    ];
    for (bytes, kind) in cases {
        let mut decoder = Decoder::new(bytes, NATIVE);
        let error = decoder.next_instruction().unwrap_err();
        assert_eq!(error.kind, *kind);
        assert_eq!(decoder.position(), 0);
        assert_eq!(decoder.next_instruction().unwrap_err(), error);
    }
}

#[test]
fn fixed_condition_width_does_not_depend_on_configuration_byte() {
    for config in 0..=255 {
        let mut bytes = vec![0x01, config];
        bytes.extend([0xFF; 14]);
        bytes.push(0x05);
        let mut decoder = Decoder::new(&bytes, NATIVE);
        assert_eq!(decoder.next_instruction().unwrap().unwrap().next_pc, 16);
        assert_eq!(decoder.next_instruction().unwrap().unwrap().opcode, 0x05);
        assert!(decoder.next_instruction().unwrap().is_none());
    }
}

#[test]
fn new_fixed_fields_reject_every_short_length() {
    for (prefix, width) in [(vec![0x01], 15), (b"\x46a\0".to_vec(), 19)] {
        for length in 0..width {
            let mut bytes = prefix.clone();
            bytes.extend(vec![0xFF; length]);
            let mut decoder = Decoder::new(&bytes, NATIVE);
            let error = decoder.next_instruction().unwrap_err();
            assert_eq!(
                error.kind,
                DecodeErrorKind::Truncated {
                    offset: prefix.len(),
                    needed: width,
                    remaining: length
                }
            );
            assert_eq!(decoder.position(), 0);
            assert_eq!(decoder.next_instruction().unwrap_err(), error);
        }
    }
    assert_eq!(
        Decoder::new(b"\x46name", NATIVE)
            .next_instruction()
            .unwrap_err()
            .kind,
        DecodeErrorKind::UnterminatedString { offset: 1 }
    );
    for opcode in [0x01, 0x46] {
        assert_eq!(
            Decoder::new(&[opcode], Profile::DarthFly19Candidate)
                .next_instruction()
                .unwrap_err()
                .kind,
            DecodeErrorKind::UnknownOpcode
        );
    }
}

#[test]
fn prefix_then_string_does_not_treat_fixed_zero_bytes_as_terminators() {
    for name in [b"".as_slice(), b"\xFF\xFE".as_slice()] {
        let mut bytes = vec![0x65];
        bytes.extend([0; 12]);
        bytes.extend(name);
        bytes.extend([0, 0x02]);
        let mut decoder = Decoder::new(&bytes, NATIVE);
        let instruction = decoder.next_instruction().unwrap().unwrap();
        assert_eq!(instruction.next_pc, 14 + name.len());
        assert_eq!(instruction.operands, &bytes[1..14 + name.len()]);
        let error = decoder.next_instruction().unwrap_err();
        assert_eq!(
            (error.pc, error.kind),
            (14 + name.len(), DecodeErrorKind::UnknownOpcode)
        );
    }
}

#[test]
fn eighth_round_truncation_and_string_errors_are_sticky() {
    for (opcode, width) in [(0x06, 4), (0x65, 12)] {
        for length in 0..width {
            let mut bytes = vec![opcode];
            bytes.extend(vec![0; length]);
            let mut decoder = Decoder::new(&bytes, NATIVE);
            let error = decoder.next_instruction().unwrap_err();
            assert_eq!(
                error.kind,
                DecodeErrorKind::Truncated {
                    offset: 1,
                    needed: width,
                    remaining: length
                }
            );
            assert_eq!(decoder.position(), 0);
            assert_eq!(decoder.next_instruction().unwrap_err(), error);
        }
    }
    for prefix in [vec![0x07], [vec![0x65], vec![0; 12]].concat()] {
        for tail in [b"".as_slice(), b"name".as_slice()] {
            let bytes = [prefix.as_slice(), tail].concat();
            let mut decoder = Decoder::new(&bytes, NATIVE);
            let error = decoder.next_instruction().unwrap_err();
            assert_eq!(
                error.kind,
                DecodeErrorKind::UnterminatedString {
                    offset: prefix.len()
                }
            );
            assert_eq!(decoder.position(), 0);
            assert_eq!(decoder.next_instruction().unwrap_err(), error);
        }
    }
    for opcode in [0x06, 0x07, 0x65] {
        assert_eq!(
            Decoder::new(&[opcode], Profile::DarthFly19Candidate)
                .next_instruction()
                .unwrap_err()
                .kind,
            DecodeErrorKind::UnknownOpcode
        );
    }
}

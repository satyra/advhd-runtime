use advhd_script::{
    audit_native_direct_transfers, DecodeErrorKind, FlowAuditError, TargetLocation,
};

#[test]
fn direct_offsets_are_absolute_and_classified_against_complete_records() {
    let mut body = Vec::new();
    for (opcode, target) in [
        (0x02, 0u32),
        (0x06, 10),
        (0x02, 25),
        (0x06, 1),
        (0x02, u32::MAX),
    ] {
        body.push(opcode);
        body.extend(target.to_le_bytes());
    }
    let audit = audit_native_direct_transfers(&body, 100).unwrap();
    assert_eq!(audit.instruction_count, 5);
    assert_eq!(
        audit
            .transfers
            .iter()
            .map(|t| t.source_pc)
            .collect::<Vec<_>>(),
        vec![0, 5, 10, 15, 20]
    );
    assert_eq!(
        audit
            .transfers
            .iter()
            .map(|t| t.location)
            .collect::<Vec<_>>(),
        vec![
            TargetLocation::InstructionStart,
            TargetLocation::InstructionStart,
            TargetLocation::BodyEnd,
            TargetLocation::InsideInstruction,
            TargetLocation::OutsideBody
        ]
    );
}

#[test]
fn conditional_redirect_prefers_nonzero_primary_without_evaluating_condition() {
    for (primary, fallback, expected) in [(16u32, 1u32, 16u32), (0, 16, 16), (0, 0, 0)] {
        let mut body = vec![0x01, 0xFF, 0xFF, 0xFF];
        body.extend(f32::NAN.to_bits().to_le_bytes());
        body.extend(primary.to_le_bytes());
        body.extend(fallback.to_le_bytes());
        body.push(0xFF);
        let audit = audit_native_direct_transfers(&body, 100).unwrap();
        assert_eq!(audit.instruction_count, 2);
        assert_eq!(audit.transfers.len(), 1);
        assert_eq!(audit.transfers[0].target, expected);
        assert_eq!(
            audit.transfers[0].location,
            TargetLocation::InstructionStart
        );
    }
}

#[test]
fn audit_does_not_treat_choice_payloads_or_string_bytes_as_top_level_transfers() {
    let body = b"\x0F\x01\0\0\x02\0\0\0\0\x02\0\0\0\0\xFF";
    let audit = audit_native_direct_transfers(body, 100).unwrap();
    assert_eq!(audit.instruction_count, 2);
    assert!(audit.transfers.is_empty());
}

#[test]
fn audit_propagates_decode_failures_instead_of_returning_partial_findings() {
    let error = audit_native_direct_transfers(&[0x02, 0, 0, 0, 0, 0xE9], 100).unwrap_err();
    let FlowAuditError::Decode(error) = error else {
        panic!("expected decode failure")
    };
    assert_eq!(error.pc, 5);
    assert_eq!(error.kind, DecodeErrorKind::UnknownOpcode);
    assert!(matches!(
        audit_native_direct_transfers(&[0x01, 0], 100).unwrap_err(),
        FlowAuditError::Decode(advhd_script::DecodeError {
            kind: DecodeErrorKind::Truncated { .. },
            ..
        })
    ));
    let empty = audit_native_direct_transfers(&[], 0).unwrap();
    assert_eq!(empty.instruction_count, 0);
    assert!(empty.transfers.is_empty());
}

#[test]
fn audit_enforces_explicit_instruction_budget() {
    assert_eq!(
        audit_native_direct_transfers(&[0x05], 1)
            .unwrap()
            .instruction_count,
        1
    );
    assert_eq!(
        audit_native_direct_transfers(&[0x05, 0x05], 1).unwrap_err(),
        FlowAuditError::InstructionLimit { limit: 1, pc: 1 }
    );
    assert_eq!(
        audit_native_direct_transfers(&[0x05], 0).unwrap_err(),
        FlowAuditError::InstructionLimit { limit: 0, pc: 0 }
    );
}

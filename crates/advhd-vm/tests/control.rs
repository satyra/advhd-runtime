use advhd_vm::{NativeControlVm, NativeProgram, StepOutcome, VmError};

fn condition(config: u8, rhs: u32, primary: u32, fallback: u32) -> Vec<u8> {
    let mut body = vec![0x01, config, 0, 0];
    body.extend(rhs.to_le_bytes());
    body.extend(primary.to_le_bytes());
    body.extend(fallback.to_le_bytes());
    body
}

#[test]
fn flag_conditions_match_emulated_original_truth_table() {
    // Order: false/false, false/true, true/false, true/true.
    let truth = [
        [true, false, true, true],
        [true, true, false, true],
        [true, false, false, true],
        [false, true, true, false],
        [false, false, true, false],
        [false, true, false, false],
    ];
    let values = [
        0u32, 0x80000000, 0x00000001, 0x80000001, 0x3F800000, 0xBF800000, 0x3F000000, 0x7F800000,
        0xFF800000, 0x7FC00000, 0x7F800001,
    ];
    for config in 0..6u8 {
        for left in [false, true] {
            for rhs in values {
                for primary in [0, 17] {
                    let mut body = condition(config, rhs, primary, 17);
                    body.extend([0x05, 0x05]);
                    let program = NativeProgram::decode(&body, 3).unwrap();
                    let mut vm = NativeControlVm::new(&program, vec![left], 0).unwrap();
                    let right = rhs & 0x7FFF_FFFF != 0;
                    let expected =
                        if truth[config as usize][usize::from(left) * 2 + usize::from(right)] {
                            16
                        } else {
                            17
                        };
                    assert_eq!(
                        vm.step().unwrap(),
                        StepOutcome::Advanced {
                            from: 0,
                            to: expected,
                            opcode: 1
                        }
                    );
                    assert_eq!(vm.flags(), &[left]);
                }
            }
        }
    }
}

#[test]
fn write_flags_preserves_other_flags_and_advances() {
    for index in 0..32u16 {
        for value in [0, 1, 2, 255] {
            for initial in [false, true] {
                let mut body = vec![0x0B];
                body.extend(index.to_le_bytes());
                body.push(value);
                let program = NativeProgram::decode(&body, 1).unwrap();
                let mut vm = NativeControlVm::new(&program, vec![initial; 32], 0).unwrap();
                vm.step().unwrap();
                for (i, &flag) in vm.flags().iter().enumerate() {
                    assert_eq!(
                        flag,
                        if i == index as usize {
                            value != 0
                        } else {
                            initial
                        }
                    );
                }
                assert_eq!(vm.pc(), 4);
                assert_eq!(vm.step().unwrap(), StepOutcome::AtEndOfBody);
            }
        }
    }
}

#[test]
fn flag_range_matches_original_route_availability_write() {
    for (value, initial) in [(1, false), (0, true), (255, false)] {
        let program_bytes = [0x0e, 11, 0, 5, 0, value];
        let program = NativeProgram::decode(&program_bytes, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![initial; 32], 0).unwrap();
        vm.step().unwrap();
        let mut expected = vec![initial; 32];
        expected[11..16].fill(value != 0);
        assert_eq!(vm.flags(), expected);
        assert_eq!(vm.pc(), program_bytes.len());
    }
}

#[test]
fn direct_jumps_and_false_conditions_use_absolute_targets() {
    let body = [0x02, 5, 0, 0, 0, 0x06, 0, 0, 0, 0];
    let program = NativeProgram::decode(&body, 2).unwrap();
    let mut vm = NativeControlVm::new(&program, vec![], 0).unwrap();
    for expected in [5, 0, 5, 0] {
        vm.step().unwrap();
        assert_eq!(vm.pc(), expected);
    }
    let mut body = condition(2, 1f32.to_bits(), 17, 16);
    body.extend([0x05, 0x05]);
    let program = NativeProgram::decode(&body, 3).unwrap();
    let mut vm = NativeControlVm::new(&program, vec![false], 0).unwrap();
    vm.step().unwrap();
    assert_eq!(vm.pc(), 17);
}

#[test]
fn unsupported_instructions_and_conditions_stop_without_mutation() {
    for opcode in [0xFF, 0x05, 0x13] {
        let body = [opcode];
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
        assert_eq!(
            vm.step().unwrap_err(),
            VmError::UnsupportedOpcode { pc: 0, opcode }
        );
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.flags(), &[true]);
    }
    for config in [6, 63, 70, 134, 255] {
        let body = condition(config, 0, 0, 0);
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
        assert_eq!(
            vm.step().unwrap_err(),
            VmError::UnsupportedCondition { pc: 0, config }
        );
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.flags(), &[true]);
    }
}

#[test]
fn invalid_indices_and_targets_do_not_change_state() {
    for index in [-1i16, 1] {
        let mut body = vec![0x0B];
        body.extend(index.to_le_bytes());
        body.push(0);
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
        assert!(matches!(
            vm.step(),
            Err(VmError::FlagIndexOutOfBounds { .. })
        ));
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.flags(), &[true]);
    }
    for target in [1u32, u32::MAX] {
        let mut body = vec![0x02];
        body.extend(target.to_le_bytes());
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
        assert_eq!(
            vm.step().unwrap_err(),
            VmError::InvalidPc {
                pc: target as usize
            }
        );
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.flags(), &[true]);
    }
}

#[test]
fn program_limits_and_entry_boundaries_are_enforced() {
    assert!(matches!(
        NativeProgram::decode(&[0x05], 0),
        Err(VmError::InstructionLimit { pc: 0, limit: 0 })
    ));
    assert!(matches!(
        NativeProgram::decode(&[0x02], 1),
        Err(VmError::Decode(_))
    ));
    let program = NativeProgram::decode(&[0x02, 5, 0, 0, 0], 1).unwrap();
    assert!(matches!(
        NativeControlVm::new(&program, vec![], 1),
        Err(VmError::InvalidPc { pc: 1 })
    ));
    let mut vm = NativeControlVm::new(&program, vec![], 5).unwrap();
    assert_eq!(vm.step().unwrap(), StepOutcome::AtEndOfBody);
}

#[test]
fn stateful_sequence_writes_compares_jumps_and_stops_at_unsupported_effect() {
    let mut body = vec![0x0B, 0, 0, 1];
    body.extend(condition(2, 1f32.to_bits(), 25, 0));
    body.extend([0x06, 29, 0, 0, 0, 0x0B, 0, 0, 0, 0x0B, 1, 0, 1, 0xFF]);
    let program = NativeProgram::decode(&body, 6).unwrap();
    let mut vm = NativeControlVm::new(&program, vec![false, false], 0).unwrap();
    for expected in [4, 20, 29, 33] {
        vm.step().unwrap();
        assert_eq!(vm.pc(), expected);
    }
    assert_eq!(vm.flags(), &[true, true]);
    assert_eq!(
        vm.step().unwrap_err(),
        VmError::UnsupportedOpcode {
            pc: 33,
            opcode: 0xFF
        }
    );
    assert_eq!(vm.pc(), 33);
    assert_eq!(vm.flags(), &[true, true]);
}

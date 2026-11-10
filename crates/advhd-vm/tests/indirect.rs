use advhd_vm::{NativeControlVm, NativeProgram, VmError};

#[test]
fn indirect_flags_match_original_fragment_truth_table() {
    let truth = [
        [true, false, true, true],
        [true, true, false, true],
        [true, false, false, true],
        [false, true, true, false],
        [false, false, true, false],
        [false, true, false, false],
    ];
    for op in 0..6u8 {
        for left in [false, true] {
            for index in 0..32 {
                for right in [false, true] {
                    for fraction in [0.0, 0.5, 0.99] {
                        let mut body = vec![1, 0x40 | op, 32, 0];
                        body.extend((index as f32 + fraction).to_le_bytes());
                        body.extend(17u32.to_le_bytes());
                        body.extend(0u32.to_le_bytes());
                        body.extend([5, 5]);
                        let program = NativeProgram::decode(&body, 3).unwrap();
                        let mut flags = vec![!right; 33];
                        flags[index] = right;
                        flags[32] = left;
                        let mut vm = NativeControlVm::new(&program, flags.clone(), 0).unwrap();
                        vm.step().unwrap();
                        let expected =
                            truth[op as usize][usize::from(left) * 2 + usize::from(right)];
                        assert_eq!(vm.pc(), if expected { 16 } else { 17 });
                        assert_eq!(vm.flags(), flags);
                    }
                }
            }
        }
    }
}

#[test]
fn indirect_flag_errors_are_atomic_and_negative_fraction_can_address_zero() {
    for value in [-1.0, 1.0, f32::NAN, f32::INFINITY, 2147483648.0] {
        let mut body = vec![1, 0x42, 0, 0];
        body.extend(value.to_le_bytes());
        body.extend([0; 8]);
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
        let error = if value == -1.0 || value == 1.0 {
            VmError::IndirectFlagIndexOutOfBounds {
                pc: 0,
                index: value as i32,
                count: 1,
            }
        } else {
            VmError::InvalidIndirectFlagIndex {
                pc: 0,
                bits: value.to_bits(),
            }
        };
        assert_eq!(vm.step(), Err(error));
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.flags(), &[true]);
    }
    let mut body = vec![1, 0x42, 0, 0];
    body.extend((-0.5f32).to_le_bytes());
    body.extend([0; 8]);
    let program = NativeProgram::decode(&body, 1).unwrap();
    let mut vm = NativeControlVm::new(&program, vec![true], 0).unwrap();
    vm.step().unwrap();
    assert_eq!(vm.pc(), 16);
}

#[test]
fn indirect_indices_match_original_conversion_vectors() {
    let cases = [
        (0, 0),
        (0x80000000, 0),
        (1, 0),
        (0x80000001, 0),
        (0x3f000000, 0),
        (0xbf000000, 0),
        (0x3fc00000, 1),
        (0xbfc00000, -1),
        (0x4effffff, 2147483520),
        (0xcf000000, i32::MIN),
    ];
    for (bits, index) in cases {
        let mut body = vec![9, 128, 0, 0];
        body.extend(u32::to_le_bytes(bits));
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![3.0, 7.0], 0).unwrap();
        if (0..2).contains(&index) {
            vm.step().unwrap();
            assert_eq!(vm.numbers()[0], if index == 0 { 3.0 } else { 7.0 });
        } else {
            assert_eq!(
                vm.step(),
                Err(VmError::IndirectNumberIndexOutOfBounds {
                    pc: 0,
                    index,
                    count: 2
                })
            );
            assert_eq!(vm.pc(), 0);
            assert_eq!(vm.numbers(), &[3.0, 7.0]);
        }
    }
    for bits in [
        0x4f000000, 0xcf000001, 0x7f800000, 0xff800000, 0x7fc00000, 0x7f800001,
    ] {
        let mut body = vec![9, 128, 0, 0];
        body.extend(u32::to_le_bytes(bits));
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![3.0], 0).unwrap();
        assert_eq!(
            vm.step(),
            Err(VmError::InvalidIndirectNumberIndex { pc: 0, bits })
        );
        assert_eq!(vm.pc(), 0);
        assert_eq!(vm.numbers(), &[3.0]);
    }
}

#[test]
fn indirect_arithmetic_reads_old_state_and_reports_zero_division() {
    for (op, want) in [(0, 3.0), (1, 6.0), (2, 0.0), (3, 9.0), (4, 1.0)] {
        let body = [9, 128 | op, 0, 0, 0, 0, 0, 0];
        let program = NativeProgram::decode(&body, 1).unwrap();
        let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![3.0], 0).unwrap();
        vm.step().unwrap();
        assert_eq!(vm.numbers(), &[want]);
    }
    let body = [9, 132, 0, 0, 0, 0, 128, 63];
    let program = NativeProgram::decode(&body, 1).unwrap();
    let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![3.0, -0.0], 0).unwrap();
    assert_eq!(vm.step(), Err(VmError::DivisionByZero { pc: 0 }));
    assert_eq!(vm.pc(), 0);
    assert_eq!(vm.numbers()[0], 3.0);
}

#[test]
fn indirect_numeric_conditions_compare_source_value_not_index() {
    for op in 0..6 {
        let mut body = vec![1, 0xc0 | op, 0, 0];
        body.extend(1.9f32.to_le_bytes());
        body.extend(17u32.to_le_bytes());
        body.extend(0u32.to_le_bytes());
        body.extend([5, 5]);
        let program = NativeProgram::decode(&body, 3).unwrap();
        for rhs in [-1.0, 2.0, 3.0, f32::NAN] {
            let mut vm =
                NativeControlVm::with_numbers(&program, vec![], vec![2.0, rhs], 0).unwrap();
            let pass = match op {
                0 => 2.0 >= rhs,
                1 => 2.0 <= rhs,
                2 => 2.0 == rhs,
                3 => 2.0 != rhs,
                4 => 2.0 > rhs,
                5 => 2.0 < rhs,
                _ => unreachable!(),
            };
            vm.step().unwrap();
            assert_eq!(vm.pc(), if pass { 16 } else { 17 });
        }
    }
}

use advhd_vm::{NativeControlVm, NativeProgram, VmError};

#[test]
fn original_mainmenu_after_reset_preserves_system_numbers_and_permanent_flags() {
    // Exact MAINMENU 0E/0D bytes, not a substitute branch or host-side reset.
    let bytes = [0x0e, 0, 0, 0xe8, 3, 0, 0x0d, 0, 0, 0xc8, 0, 0, 0, 0, 0];
    let program = NativeProgram::decode(&bytes, 2).unwrap();
    let mut vm =
        NativeControlVm::with_numbers(&program, vec![true; 4000], vec![37.0; 300], 0).unwrap();
    vm.step().unwrap();
    vm.step().unwrap();
    assert!(vm.flags()[..1000].iter().all(|flag| !flag));
    assert!(vm.flags()[1000..].iter().all(|flag| *flag));
    assert!(vm.numbers()[..200].iter().all(|number| *number == 0.0));
    assert!(vm.numbers()[200..].iter().all(|number| *number == 37.0));
    assert_eq!(vm.pc(), bytes.len());
}

#[test]
fn number_range_rejects_out_of_bounds_before_mutating_state_or_advancing() {
    let program = NativeProgram::decode(&[0x0d, 2, 0, 2, 0, 0, 0, 0, 0], 1).unwrap();
    let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![5.0; 3], 0).unwrap();
    assert!(matches!(
        vm.step(),
        Err(VmError::NumberRangeOutOfBounds {
            pc: 0,
            start: 2,
            end: 4,
            count: 3
        })
    ));
    assert_eq!(vm.pc(), 0);
    assert_eq!(vm.numbers(), &[5.0; 3]);
}
#[test]
fn nonpositive_count_skips_range_and_negative_start_is_rejected_for_positive_count() {
    for count in [0_i16, -1] {
        let mut bytes = vec![0x0d, 0xff, 0xff];
        bytes.extend(count.to_le_bytes());
        bytes.extend(9.0_f32.to_le_bytes());
        let program = NativeProgram::decode(&bytes, 1).unwrap();
        let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![2.0; 3], 0).unwrap();
        vm.step().unwrap();
        assert_eq!(vm.numbers(), &[2.0; 3]);
        assert_eq!(vm.pc(), bytes.len());
    }
    let program = NativeProgram::decode(&[0x0d, 0xff, 0xff, 1, 0, 0, 0, 0, 0], 1).unwrap();
    let mut vm = NativeControlVm::with_numbers(&program, vec![], vec![2.0; 3], 0).unwrap();
    assert!(matches!(
        vm.step(),
        Err(VmError::NumberIndexOutOfBounds {
            pc: 0,
            index: -1,
            count: 3
        })
    ));
    assert_eq!(vm.pc(), 0);
    assert_eq!(vm.numbers(), &[2.0; 3]);
}

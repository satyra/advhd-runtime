use advhd_vm::{NativeProgram, RuntimeRequirement};

#[test]
fn inventories_beyond_first_blocker_without_claiming_host_support() {
    let body = [0x64, 0, 0x16, 0, 0, 4, b'x', 0, 5, 0xff];
    let program = NativeProgram::decode(&body, 20).unwrap();
    let requirements: Vec<_> = program.runtime_requirements().collect();
    assert_eq!(
        requirements.iter().map(|r| r.pc).collect::<Vec<_>>(),
        [0, 2, 5, 8, 9]
    );
    assert_eq!(
        requirements
            .iter()
            .map(|r| r.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::SceneCaptureHost,
            RuntimeRequirement::MessageWindowHost,
            RuntimeRequirement::ScriptResolver,
            RuntimeRequirement::ReturnFrame,
            RuntimeRequirement::Unimplemented,
        ]
    );
}

#[test]
fn unsupported_parameter_variants_are_not_counted_as_control_support() {
    for config in 0..=255u8 {
        for (opcode, width, valid) in [(1, 15, config & 0x3f <= 5), (9, 7, config & 0x7f <= 4)] {
            let mut body = vec![0; width + 1];
            body[0] = opcode;
            body[1] = config;
            let program = NativeProgram::decode(&body, 1).unwrap();
            let actual = program.runtime_requirements().next().unwrap().requirement;
            let expected = if valid {
                RuntimeRequirement::ControlState
            } else if opcode == 1 {
                RuntimeRequirement::UnsupportedCondition(config)
            } else {
                RuntimeRequirement::UnsupportedArithmetic(config)
            };
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn numeric_range_and_source_limited_snapshot_reset_report_their_actual_requirements() {
    let bytes = [0x0d, 0, 0, 1, 0, 0, 0, 0, 0, 0xfd];
    let program = NativeProgram::decode(&bytes, 2).unwrap();
    assert_eq!(
        program
            .runtime_requirements()
            .map(|entry| entry.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::ControlState,
            RuntimeRequirement::Unimplemented
        ]
    );
    let main = program.with_origin("MAINMENU".into());
    assert_eq!(
        main.runtime_requirements()
            .map(|entry| entry.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::ControlState,
            RuntimeRequirement::NativeSnapshotResetHost
        ]
    );
}

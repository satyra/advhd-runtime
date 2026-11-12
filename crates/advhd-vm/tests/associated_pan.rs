use advhd_vm::{associated_pan, mono_pan_matrix, planar_pan_x, PanTable};

/// Results from the original 1.9.9.10 executable's 499210, 48B560 and 489C00
/// executed in an x86 harness. D3DX matrix operations and object lookup were
/// supplied by the harness; these are not recordings of a live game session.
#[test]
fn associated_pan_matches_native_machine_code() {
    // Native promotes the f32 subtraction to f64 before division and scaling.
    // Keeping these operations in f32 incorrectly rounds this to -747.
    assert_eq!(associated_pan(-1262.928, 0.0, 616, 1920), -746);
    for (x, local, world, roll, expected) in [
        (652.0, 1.0, 1.0, 0.0, 203),
        (652.0, 1.0, 1.5, 0.0, 111),
        (652.0, 0.8, 1.5, 0.0, 166),
        (0.0, 1.0, 1.5, 0.0, -465),
        (2000.0, 1.0, 1.0, 0.0, 750),
        (652.0, 1.0, 1.0, 30.0, 387),
        (652.0, 0.8, 1.5, 30.0, 387),
        (652.0, 1.0, 1.0, -45.0, 30),
    ] {
        let projected = planar_pan_x(
            [616, 1080],
            [1920, 1080],
            [x, 0.0],
            [local, 1.0],
            roll,
            [world, world],
        );
        let pan = associated_pan(projected, 308.0, 616, 1920);
        assert_eq!(
            pan, expected,
            "x={x} local={local} world={world} roll={roll}"
        );
        let [left, right] = mono_pan_matrix(pan);
        assert!((left + right - 1.0).abs() < f32::EPSILON);
        assert_eq!(left > right, pan < 0);
    }
}

#[test]
#[ignore = "requires locally extracted original PAN2 file in ADVHD_PAN_PATH"]
fn original_pan_table_and_truncation_boundaries() {
    let path = std::env::var_os("ADVHD_PAN_PATH").expect("set ADVHD_PAN_PATH");
    let bytes = std::fs::read(path).unwrap();
    let table = PanTable::parse(&bytes).unwrap();
    assert_eq!(bytes.len(), 1296);
    assert_eq!(table.0.len(), 9);
    assert_eq!(table.0.iter().map(|s| s.images.len()).sum::<usize>(), 95);
    assert_eq!(table.reference(b"charANN", b"ST02A_S"), Some(308.0));
    assert_eq!(table.reference(b"charANN", b"st02b_o"), Some(-1582.0));
    assert_eq!(table.reference(b"charHIN", b"ST01B_S"), Some(369.0));
    assert_eq!(table.reference(b"charIYO", b"ST03B_S"), Some(-243.0));
    assert_eq!(table.reference(b"charRIR", b"ST05_MV_O"), Some(-773.0));
    assert_eq!(table.reference(b"charann", b"ST02A_S"), None);
    // Native _wcsnicmp uses the incoming image-stem length, not table-prefix length.
    assert_eq!(table.reference(b"charANN", b"ST02A_S_suffix"), None);
    assert_eq!(table.reference(b"charANN", b"ST02A"), Some(-497.0));
    for end in 0..bytes.len() {
        assert!(
            PanTable::parse(&bytes[..end]).is_err(),
            "accepted truncated PAN2 at {end}"
        );
    }
}

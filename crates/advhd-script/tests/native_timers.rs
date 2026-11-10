use advhd_script::native_timers::*;

#[test]
fn create_preserves_raw_names_float_bits_and_signed_byte_indirection() {
    for config in 0..=255 {
        let mut bytes = vec![0x81, 0x40, 0, config];
        bytes.extend(0x80000000u32.to_le_bytes());
        let p = TimerCreateParameters::parse(&bytes).unwrap();
        assert_eq!(p.name, &[0x81, 0x40]);
        assert_eq!(p.duration.to_bits(), 0x80000000);
        assert_eq!(p.duration_is_indirect(), config >= 128);
    }
    assert_eq!(
        TimerCreateParameters::parse(b"name"),
        Err(TimerParameterError::MissingNameTerminator)
    );
    for size in [0, 1, 4, 6] {
        let mut bytes = vec![0];
        bytes.extend(vec![0; size]);
        assert_eq!(
            TimerCreateParameters::parse(&bytes),
            Err(TimerParameterError::InvalidCreateTail { actual: size })
        );
    }
}

#[test]
fn wait_has_independent_mode_and_exact_callback_boundary() {
    for mode in 0..=255 {
        let bytes = [b't', 0, mode, b'c', 0];
        let p = TimerWaitParameters::parse(&bytes).unwrap();
        assert_eq!((p.name, p.mode, p.callback), (&b"t"[..], mode, &b"c"[..]));
    }
    assert_eq!(
        TimerWaitParameters::parse(b"t\0"),
        Err(TimerParameterError::MissingMode)
    );
    assert_eq!(
        TimerWaitParameters::parse(b"t\0\x01"),
        Err(TimerParameterError::MissingCallbackTerminator)
    );
    assert_eq!(
        TimerWaitParameters::parse(b"t\0\x01\0x"),
        Err(TimerParameterError::TrailingBytes)
    );
    assert!(TimerWaitParameters::parse(b"t\0\xff\0")
        .unwrap()
        .callback
        .is_empty());
}

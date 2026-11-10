use advhd_script::native_animation::*;

#[test]
fn parameters_preserve_names_bits_and_signed_repeat() {
    let mut bytes = b"\x81\x40\0effect\0".to_vec();
    bytes.extend(1u16.to_le_bytes());
    bytes.extend([2, 0xfc]);
    for value in [5.0f32, 6.0, -0.0, 4.0, 0.4] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend((-1i16).to_le_bytes());
    bytes.extend(0.25f32.to_le_bytes());
    let p = AnimationParameters::parse(&bytes).unwrap();
    assert_eq!(p.layer_name, b"\x81\x40");
    assert_eq!(p.animation_name, b"effect");
    assert_eq!(
        (p.group, p.curve, p.indirect_mask, p.repeat),
        (1, 2, 0xfc, -1)
    );
    assert_eq!(
        p.values.map(f32::to_bits),
        [5.0f32, 6.0, -0.0, 4.0].map(f32::to_bits)
    );
    assert_eq!((p.duration_seconds, p.delay_seconds), (0.4, 0.25));
    for end in 0..bytes.len() {
        assert!(AnimationParameters::parse(&bytes[..end]).is_err());
    }
    bytes.push(0);
    assert!(AnimationParameters::parse(&bytes).is_err());
}

#[test]
fn wait_parameters_do_not_conflate_wait_mode_flag_and_callback() {
    let bytes = b"layer\0effect\0\xff\xff\x03\x80callback\0";
    let p = AnimationWaitParameters::parse(bytes).unwrap();
    assert_eq!((p.repeat_override, p.wait_mode, p.flag), (-1, 3, 0x80));
    assert_eq!(p.callback, b"callback");
    for end in 0..bytes.len() {
        assert!(AnimationWaitParameters::parse(&bytes[..end]).is_err());
    }
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert!(AnimationWaitParameters::parse(&trailing).is_err());
}

#[test]
fn channel_dispatch_matches_original_machine_code() {
    let mut observed = vec![];
    for group in 0..11 {
        for &(channel, source) in animation_channels(group).unwrap() {
            observed.push(format!(
                "{group} {channel} {}",
                [1.0f32, 2.0, 3.0, 4.0][source].to_bits()
            ));
        }
    }
    let expected: Vec<_> =
        include_str!("../../../tests/compatibility/ws2-animation-channel-evidence.txt")
            .lines()
            .collect();
    assert_eq!(observed, expected);
    for group in [11, 255, u16::MAX] {
        assert_eq!(
            animation_channels(group),
            Err(AnimationParameterError::UnsupportedGroup(group))
        );
    }
}

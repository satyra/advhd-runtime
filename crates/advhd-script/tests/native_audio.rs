use advhd_script::native_audio::{BgmParameters, SoundParameters};

#[test]
fn decode_observed_audio_tails_and_reject_every_truncation() {
    // Numeric operands from the real opening; names here are synthetic.
    let mut bgm = b"slot\0clip\0".to_vec();
    bgm.extend([0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 10, 0, 1, 0, 0, 0, 0]);
    let p = BgmParameters::parse(&bgm).unwrap();
    assert_eq!(
        (
            p.first_seconds,
            p.second_seconds,
            p.control_i16,
            p.level,
            p.control_u8,
            p.control_u32
        ),
        (0.0, 0.0, -1, 10, 1, 0)
    );
    for len in 0..bgm.len() {
        assert!(BgmParameters::parse(&bgm[..len]).is_err());
    }
    bgm.push(0);
    assert!(BgmParameters::parse(&bgm).is_err());
    let mut sound = b"slot\0clip\0".to_vec();
    sound.extend([
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
    ]);
    let p = SoundParameters::parse(&sound).unwrap();
    assert_eq!(
        (
            p.control_i16,
            p.level,
            p.boolean_byte,
            p.control_a,
            p.control_b,
            p.control_u8,
            p.control_u32
        ),
        (0, 10, 0, 0, 0, 1, 0)
    );
    for len in 0..sound.len() {
        assert!(SoundParameters::parse(&sound[..len]).is_err());
    }
    sound.push(0);
    assert!(SoundParameters::parse(&sound).is_err());
}

#[test]
fn stop_exact_tail_and_terminator() {
    use advhd_script::native_audio::{AudioParameterError, AudioStopParameters};
    let mut b = b"se01\0".to_vec();
    b.extend(0.5f32.to_le_bytes());
    let p = AudioStopParameters::parse(&b).unwrap();
    assert_eq!(p.pattern, b"se01");
    assert_eq!(p.seconds, 0.5);
    assert_eq!(
        AudioStopParameters::parse(b"se01"),
        Err(AudioParameterError::MissingTerminator)
    );
    b.push(0);
    assert_eq!(
        AudioStopParameters::parse(&b),
        Err(AudioParameterError::InvalidTailLength)
    );
}

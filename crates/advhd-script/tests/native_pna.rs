use advhd_script::native_pna::*;
#[test]
fn pna_key_layout_signed_index_flag_and_exact_bounds() {
    let bytes = b"layer\0animation\0\xff\xff\0\0\x80\x3e\xff";
    let p = PnaKeyParameters::parse(bytes).unwrap();
    assert_eq!((p.layer, p.animation), (&b"layer"[..], &b"animation"[..]));
    assert_eq!(p.frame, -1);
    assert_eq!(p.fraction, 0.25);
    assert!(p.flag);
    for end in 0..bytes.len() {
        assert!(PnaKeyParameters::parse(&bytes[..end]).is_err());
    }
    let mut extra = bytes.to_vec();
    extra.push(0);
    assert!(PnaKeyParameters::parse(&extra).is_err());
}

#[test]
fn playback_layout_requires_complete_callback_and_exact_tail() {
    let mut bytes = b"layer\0anim\0".to_vec();
    bytes.extend(0.24f32.to_le_bytes());
    bytes.extend((-1i16).to_le_bytes());
    bytes.extend(0.5f32.to_le_bytes());
    bytes.extend(b"\x02callback\0");
    let p = PnaPlayParameters::parse(&bytes).unwrap();
    assert_eq!((p.duration, p.repeats, p.delay, p.mode), (0.24, -1, 0.5, 2));
    assert_eq!(p.callback, b"callback");
    for end in 0..bytes.len() {
        assert!(PnaPlayParameters::parse(&bytes[..end]).is_err());
    }
    bytes.push(0);
    assert!(PnaPlayParameters::parse(&bytes).is_err());
}

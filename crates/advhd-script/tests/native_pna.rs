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

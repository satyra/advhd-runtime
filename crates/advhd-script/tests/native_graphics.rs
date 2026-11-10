use advhd_script::native_graphics::{
    graphics_creation_effect, GraphicsCreationEffect, GraphicsLoadParameters,
    GraphicsParameterError,
};
#[test]
fn flags_match_original_x86_argument_observations() {
    for line in include_str!("../../../tests/compatibility/ws2-graphics-flags.txt").lines() {
        let v: Vec<u8> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let bytes = [b'l', 0, b'r', 0, v[0], v[1]];
        let args = GraphicsLoadParameters::parse(&bytes).unwrap();
        assert_eq!(
            (u8::from(args.option_flag), args.option_value),
            (v[2], v[3])
        );
    }
}
#[test]
fn constructor_branches_match_original_x86_targets() {
    use GraphicsCreationEffect::*;
    for (value, expected) in [
        (i32::MIN, PreserveEvents),
        (-2, PreserveEvents),
        (-1, PreserveEvents),
        (0, Failed),
        (1, CancelLayerEvents),
        (2, CancelLayerEvents),
        (i32::MAX, CancelLayerEvents),
    ] {
        assert_eq!(graphics_creation_effect(value), expected);
    }
}
#[test]
fn names_remain_bytes_and_malformed_operands_are_rejected() {
    let valid = b"\x81\x40\0\xff\0\xff\x80";
    let args = GraphicsLoadParameters::parse(valid).unwrap();
    assert_eq!(args.layer_name, b"\x81\x40");
    assert_eq!(args.resource_name, b"\xff");
    for len in 0..valid.len() {
        assert!(GraphicsLoadParameters::parse(&valid[..len]).is_err());
    }
    assert_eq!(
        GraphicsLoadParameters::parse(b"\0\0\0\0\0"),
        Err(GraphicsParameterError::InvalidTrailingLength { actual: 3 })
    );
    assert!(GraphicsLoadParameters::parse(b"\0\0\0\0").is_ok());
}

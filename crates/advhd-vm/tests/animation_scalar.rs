use advhd_vm::{AnimationCurve, OneShotAnimationScalar, TransitionClockPhase};

#[test]
fn scalar_frames_match_original_arithmetic_with_explicit_sine_boundary() {
    let mut scalar = None;
    for line in
        include_str!("../../../tests/compatibility/ws2-animation-scalar-evidence.txt").lines()
    {
        let v: Vec<u32> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        if v[0] != 0 {
            scalar = Some(OneShotAnimationScalar::new(
                AnimationCurve::try_from(v[1] as u8).unwrap(),
                f32::from_bits(v[2]),
                v[3],
                v[4],
                v[5],
            ));
        }
        let scalar = scalar.as_mut().unwrap();
        let actual = scalar.advance(v[6]);
        let phase = match scalar.phase() {
            TransitionClockPhase::Delay => 1,
            TransitionClockPhase::Active => 2,
            TransitionClockPhase::Finished => 3,
        };
        assert_eq!(phase, v[7]);
        // Original imported sine is substituted by math.sin in the probe.
        // Cross-platform libm last-bit identity is not claimed.
        for (actual, bits) in [(actual, v[8]), (scalar.accumulated(), v[9])] {
            let expected = f32::from_bits(bits);
            assert!(
                (actual - expected).abs() <= 2.0e-6 * expected.abs().max(1.0),
                "{actual} != {expected}: {line}"
            );
        }
    }
    assert_eq!(AnimationCurve::try_from(4), Err(4));
}

#[test]
fn scalar_returns_increment_and_finishes_once_without_a_host_event() {
    let mut scalar = OneShotAnimationScalar::new(AnimationCurve::Linear, -20.0, 100, 0, 100);
    assert_eq!(scalar.advance(25), -5.0);
    assert_eq!(scalar.advance(25), -5.0);
    assert_eq!(scalar.accumulated(), -10.0);
    assert_eq!(scalar.advance(100), -10.0);
    assert_eq!(scalar.phase(), TransitionClockPhase::Finished);
    assert_eq!(scalar.advance(100), 0.0);
}

use advhd_vm::*;
fn segment(displacement: [f32; 2], duration: u32) -> PositionAnimationSegment {
    PositionAnimationSegment {
        displacement,
        duration,
        delay: 0,
        curve: AnimationCurve::Decelerating,
    }
}
#[test]
fn queued_position_segments_and_replays_match_native_manager() {
    let name = vec![97];
    let mut bank = PositionAnimationBank::default();
    let mut position = [0.0; 3];
    let mut events = 0;
    for line in
        include_str!("../../../tests/compatibility/ws2-animation-manager-evidence.txt").lines()
    {
        let v: Vec<u32> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        if v[0] != 0 {
            bank = PositionAnimationBank::default();
            position = [0.0; 3];
            events = 0;
            bank.register(name.clone(), segment([35.0, 20.0], 400))
                .unwrap();
            if v[1] == 2 {
                bank.register(name.clone(), segment([-35.0, -20.0], 100))
                    .unwrap();
            }
            bank.start(&name, v[2] as u16).unwrap();
        }
        events += bank.advance(&mut position, v[3], 16).len();
        for (actual, bits) in position.iter().zip(&v[4..7]) {
            let expected = f32::from_bits(*bits);
            assert!(
                (*actual - expected).abs() <= 2e-6 * expected.abs().max(1.0),
                "{line}: {position:?}"
            );
        }
        assert_eq!(u32::from(bank.contains(&name)), v[7]);
        assert_eq!(events, v[8] as usize);
    }
}
#[test]
fn registration_is_dormant_and_completion_is_emitted_once() {
    let name = vec![97];
    let mut bank = PositionAnimationBank::default();
    let mut position = [1.0, 2.0, 3.0];
    assert_eq!(
        bank.start(&name, 0),
        Err(PositionAnimationError::MissingName)
    );
    bank.register(name.clone(), segment([4.0, 5.0], 1)).unwrap();
    assert!(bank.advance(&mut position, 100, 100).is_empty());
    assert_eq!(position, [1.0, 2.0, 3.0]);
    bank.start(&name, 0).unwrap();
    assert_eq!(
        bank.register(name.clone(), segment([4.0, 5.0], 1)),
        Err(PositionAnimationError::AlreadyRunning)
    );
    assert_eq!(
        bank.start(&name, 0),
        Err(PositionAnimationError::AlreadyRunning)
    );
    assert_eq!(bank.advance(&mut position, 1, 1), [name]);
    assert_eq!(position, [5.0, 7.0, 3.0]);
    assert!(bank.advance(&mut position, 1, 1).is_empty());
}

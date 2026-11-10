use advhd_vm::{OneShotTransitionDriver, TransitionClock};
#[test]
fn driver_matches_original_clock_release_and_event_emission() {
    let rows: Vec<Vec<u32>> =
        include_str!("../../../tests/compatibility/ws2-transition-driver-evidence.txt")
            .lines()
            .map(|line| {
                line.split_whitespace()
                    .map(|v| v.parse().unwrap())
                    .collect()
            })
            .collect();
    let (sequences, remainder) = rows.as_chunks::<7>();
    assert!(remainder.is_empty());
    for sequence in sequences {
        let first = &sequence[0];
        let mut driver = OneShotTransitionDriver::default();
        assert!(driver.try_start(
            TransitionClock::new(first[0], first[1], first[2]),
            first[3] == 0
        ));
        assert!(!driver.try_start(TransitionClock::new(1, 0, 1), false));
        for row in sequence {
            let result = driver.advance(row[4]);
            assert_eq!(u32::from(result.clock_finished), row[5]);
            assert_eq!(u32::from(result.completion_event), row[6]);
            assert_eq!(u32::from(driver.clock().is_some()), row[7]);
        }
        assert!(driver.try_start(TransitionClock::new(1, 0, 1), true));
        assert!(driver.advance(1).completion_event);
        assert!(!driver.advance(1).completion_event);
    }
}

use advhd_vm::{TimerClock, TimerScale};

#[test]
fn timer_update_matches_original_state_event_and_removal() {
    let mut count = 0;
    for row in include_str!("../../../tests/compatibility/ws2-timer-clock-evidence.txt").lines() {
        let v: Vec<u32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let mut clock = TimerClock {
            running: v[0] != 0,
            duration_ticks: v[1],
            elapsed_ticks: v[2],
        };
        let expired = clock.advance(v[3]);
        assert_eq!(u32::from(clock.running), v[4], "{row}");
        assert_eq!(clock.elapsed_ticks, v[5], "{row}");
        assert_eq!(u32::from(expired), v[6], "{row}");
        assert_eq!(u32::from(!expired), v[7], "{row}");
        count += 1;
    }
    assert_eq!(count, 240);
}

#[test]
fn timer_scaling_matches_original_unsigned_float_conversion() {
    let mut count = 0;
    for row in include_str!("../../../tests/compatibility/ws2-timer-scale-evidence.txt").lines() {
        let v: Vec<u32> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let scale = match f32::from_bits(v[1]) {
            1.0 => TimerScale::Normal,
            0.33 => TimerScale::Fast,
            0.000001 => TimerScale::Fastest,
            other => panic!("unexpected native scale factor {other}"),
        };
        let mut clock = TimerClock::new(v[0]);
        clock.elapsed_ticks = 17;
        clock.scale_duration(scale);
        assert_eq!(clock.duration_ticks, v[2], "{row}");
        assert_eq!(clock.elapsed_ticks, 17);
        assert!(clock.running);
        count += 1;
    }
    assert_eq!(count, 27);
}

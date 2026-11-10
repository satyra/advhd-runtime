use advhd_vm::{TimerBank, TimerScale};

fn name(hex: &str) -> Vec<u16> {
    if hex == "-" {
        return vec![];
    }
    let (units, remainder) = hex.as_bytes().as_chunks::<4>();
    assert!(remainder.is_empty());
    units
        .iter()
        .map(|unit| {
            let lo = u8::from_str_radix(std::str::from_utf8(&unit[..2]).unwrap(), 16).unwrap();
            let hi = u8::from_str_radix(std::str::from_utf8(&unit[2..]).unwrap(), 16).unwrap();
            u16::from_le_bytes([lo, hi])
        })
        .collect()
}

#[test]
fn create_replace_and_rehash_order_match_original_pool() {
    let mut bank = TimerBank::default();
    let mut count = 0;
    for row in include_str!("../../../tests/compatibility/ws2-timer-order-evidence.txt").lines() {
        let v: Vec<_> = row.split_whitespace().collect();
        if v[0] == "1" {
            bank = TimerBank::default();
        }
        bank.create(name(v[1]), v[2].parse().unwrap());
        assert_eq!(bank.bucket_count(), v[3].parse::<usize>().unwrap(), "{row}");
        if v[4] != "*" {
            let expected: Vec<_> = v[4]
                .split(';')
                .map(|entry| {
                    let (n, duration) = entry.split_once(':').unwrap();
                    (name(n), duration.parse::<u32>().unwrap())
                })
                .collect();
            let actual: Vec<_> = bank
                .iter()
                .map(|(n, clock)| {
                    assert!(clock.running);
                    assert_eq!(clock.elapsed_ticks, 0);
                    (n.to_vec(), clock.duration_ticks)
                })
                .collect();
            assert_eq!(actual, expected, "after {}", v[1]);
        }
        count += 1;
    }
    assert_eq!(count, 528);
}

#[test]
fn expiration_removes_once_in_native_iteration_order() {
    let mut bank = TimerBank::default();
    for i in 0..70 {
        bank.create(format!("t{i}").encode_utf16().collect(), 100);
    }
    let order: Vec<_> = bank.iter().map(|(name, _)| name.to_vec()).collect();
    assert!(bank.advance(99).is_empty());
    assert_eq!(bank.advance(1), order);
    assert!(bank.advance(1000).is_empty());
    assert_eq!(bank.bucket_count(), 512); // no shrinking on erase
    bank.create(vec![65], 1000);
    bank.advance(900);
    assert!(bank.scale(&[65], TimerScale::Fast));
    assert_eq!(bank.advance(0), [vec![65]]); // total duration, not remaining time
}

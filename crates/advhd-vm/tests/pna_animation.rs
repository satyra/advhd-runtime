use advhd_vm::*;
#[test]
fn registration_matches_original_track_routine() {
    let mut bank = PnaAnimationBank::default();
    let name: Vec<_> = "animation".encode_utf16().collect();
    for line in include_str!("../../../tests/compatibility/ws2-pna-key-evidence.txt").lines() {
        let parts: Vec<_> = line.split('|').collect();
        let key = PnaKey {
            frame: parts[0].parse().unwrap(),
            fraction: f32::from_bits(parts[1].parse().unwrap()),
            flag: parts[2] == "1",
        };
        assert_eq!(bank.register(name.clone(), key).unwrap(), parts[3] == "1");
        let track = bank.track(&name).unwrap();
        let expected: Vec<_> = parts[4]
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let p: Vec<_> = s.split(',').collect();
                (
                    p[0].parse::<i16>().unwrap(),
                    p[1].parse::<u32>().unwrap(),
                    p[2] == "1",
                )
            })
            .collect();
        assert_eq!(
            track
                .keys()
                .iter()
                .map(|k| (k.frame, k.fraction.to_bits(), k.flag))
                .collect::<Vec<_>>(),
            expected
        );
        let frames: Vec<i16> = parts[5]
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(track.unique_frames(), frames);
    }
    let before = bank.track(&name).unwrap().keys().to_vec();
    assert_eq!(
        bank.register(
            name.clone(),
            PnaKey {
                frame: 0,
                fraction: f32::NAN,
                flag: false
            }
        ),
        Err(PnaKeyError::NonFiniteFraction)
    );
    assert_eq!(bank.track(&name).unwrap().keys(), before);
}

fn track_bank() -> PnaAnimationBank {
    let mut bank = PnaAnimationBank::default();
    for frame in 0..4 {
        bank.register(
            vec![1],
            PnaKey {
                frame,
                fraction: frame as f32 / 4.0,
                flag: false,
            },
        )
        .unwrap();
    }
    bank
}
#[test]
fn playback_matches_original_start_clock_frame_and_completion() {
    let mut bank = track_bank();
    let mut current = None;
    let mut events = 0;
    for line in include_str!("../../../tests/compatibility/ws2-pna-clock-evidence.txt").lines() {
        let v: Vec<u32> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let config = (v[0], v[1], v[2]);
        if current != Some(config) {
            bank = track_bank();
            bank.play_once(&[1], v[0], v[1], v[2]).unwrap();
            events = 0;
            current = Some(config);
            assert_eq!(bank.track(&[1]).unwrap().keys().len(), 5);
            assert_eq!(bank.track(&[1]).unwrap().current_frame(), None);
            assert!(!bank
                .register(
                    vec![1],
                    PnaKey {
                        frame: 8,
                        fraction: 1.0,
                        flag: false
                    }
                )
                .unwrap());
        }
        events += bank.advance(v[3]).len();
        let track = bank.track(&[1]).unwrap();
        assert_eq!(track.current_frame(), Some(v[4] as i16), "{line}");
        assert_eq!(track.current_key(), Some(v[5] as usize), "{line}");
        assert_eq!(track.finished(), v[6] == 3, "{line}");
        assert_eq!(track.elapsed(), Some(v[7]));
        assert_eq!(events, v[8] as usize, "{line}");
    }
}

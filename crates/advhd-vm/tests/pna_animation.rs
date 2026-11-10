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

use advhd_vm::*;
#[test]
fn native_clock_and_single_completion() {
    let mut shake = None;
    let mut key = None;
    let mut events = 0;
    for line in include_str!("../../../tests/compatibility/ws2-shake-clock-evidence.txt").lines() {
        let v: Vec<u32> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        if key != Some((v[0], v[1])) {
            key = Some((v[0], v[1]));
            shake = Some(SceneShake::new(2, [20., 20.], v[0], v[1]).unwrap());
            events = 0;
        }
        let s = shake.as_mut().unwrap();
        events += u32::from(s.advance(v[2]));
        assert_eq!(u32::from(s.active()), v[3]);
        assert_eq!(s.elapsed(), v[4]);
        assert_eq!(events, v[5]);
    }
}
#[test]
fn original_random_draw_offsets_and_rng_consumption() {
    for line in include_str!("../../../tests/compatibility/ws2-shake-draw-evidence.txt").lines() {
        let v: Vec<_> = line.split_whitespace().collect();
        let n = |i: usize| v[i].parse::<u32>().unwrap();
        let s =
            SceneShake::new(2, [v[0].parse().unwrap(), v[1].parse().unwrap()], 300, 16).unwrap();
        let samples = [n(2), n(3)];
        let mut random = samples.into_iter();
        let offset = s.draw_offset(n(4) as u8, || random.next().unwrap());
        assert_eq!(random.len(), n(8) as usize);
        assert_eq!(offset.is_some(), n(5) != 0);
        if let Some(o) = offset {
            assert_eq!(o.map(f32::to_bits), [n(6), n(7)]);
        }
    }
}
#[test]
fn nonblocking_dispatch_rejects_unknown_modes_atomically() {
    for mode in [0, 1] {
        let mut code = vec![0x67, 3, 2, 0, 0];
        for f in [0.3f32, 20., 20., 0., 0.] {
            code.extend(f.to_le_bytes());
        }
        code.push(mode);
        let p = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        let result = vm.step_scene_shake(TransitionSettings {
            speed: 0,
            first_tick_cap: 16,
        });
        if mode == 0 {
            assert!(result.is_ok());
            assert_eq!(vm.control().pc(), 26);
            assert!(vm.scene_shake().unwrap().active());
        } else {
            assert!(result.is_err());
            assert_eq!(vm.control().pc(), 0);
            assert!(vm.scene_shake().is_none());
        }
    }
}

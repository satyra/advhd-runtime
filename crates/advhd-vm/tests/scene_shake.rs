use advhd_vm::*;

fn shake_code(repeats: i16, duration: f32, mode: u8) -> Vec<u8> {
    let mut code = vec![0x67, 3, 2];
    code.extend(repeats.to_le_bytes());
    for f in [duration, 20., 20., 0., 0.] {
        code.extend(f.to_le_bytes());
    }
    code.push(mode);
    code
}

#[test]
fn repeating_radial_blur_uses_native_extent_and_stops_after_current_cycle() {
    let mut code = vec![0x67, 2, 2, 0xff, 0xff];
    for f in [0.06f32, 0.1, 0.15, 0.0, 0.0] {
        code.extend(f.to_le_bytes());
    }
    code.extend([0, 0x68, 0]);
    let program = NativeProgram::decode(&code, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let settings = TransitionSettings {
        speed: 0,
        first_tick_cap: 16,
    };
    vm.step_scene_shake(settings).unwrap();
    for (delta, elapsed, extent) in [
        (0, 0, 0.1),
        (15, 15, 0.125),
        (15, 30, 0.15),
        (15, 45, 0.125),
        (15, 60, 0.1),
        (1, 1, 0.10013695),
        (119, 60, 0.1),
    ] {
        assert!(!vm.advance_scene_shake(delta));
        let shake = vm.scene_shake().unwrap();
        assert_eq!(shake.elapsed(), elapsed);
        assert_eq!(
            shake.draw_frame(2, [1280, 720], || panic!("radial blur consumed RNG")),
            Some(SceneShakeFrame::RadialBlur { extent })
        );
    }
    vm.step_scene_shake(settings).unwrap();
    assert!(vm.advance_scene_shake(1));
    assert!(!vm.scene_shake().unwrap().active());
}

#[test]
fn type_four_scales_from_raw_displacement_and_clamps_positive_translation() {
    let mut code = shake_code(0, 0.35, 0);
    code[1] = 4;
    code[9..13].copy_from_slice(&50.0f32.to_le_bytes());
    code[13..17].copy_from_slice(&50.0f32.to_le_bytes());
    let program = NativeProgram::decode(&code, 1).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    vm.step_scene_shake(TransitionSettings {
        speed: 0,
        first_tick_cap: 16,
    })
    .unwrap();
    let shake = vm.scene_shake().unwrap();
    for (random, offset, scale) in [
        ([0, 0], [-25.0, -25.0], [1.019_531_3, 1.0347222]),
        ([49, 49], [0.0, 0.0], [1.01875, 1.0333333]),
        ([20, 31], [-5.0, 0.0], [1.003_906_3, 1.0083333]),
    ] {
        let mut random = random.into_iter();
        assert_eq!(
            shake.draw_frame(2, [1280, 720], || random.next().unwrap()),
            Some(SceneShakeFrame::Transform { offset, scale })
        );
    }
    assert!(!vm.has_pending_shake_wait());
}

#[test]
fn stop_shake_distinguishes_finishing_current_cycle_from_stopping_immediately() {
    for operand in [0, 1, 255] {
        let mut code = shake_code(3, 0.3, 0);
        code.extend([0x68, operand]);
        let program = NativeProgram::decode(&code, 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        let settings = TransitionSettings {
            speed: 0,
            first_tick_cap: 16,
        };
        vm.step_scene_shake(settings).unwrap();
        assert!(!vm.advance_scene_shake(16));
        vm.step_scene_shake(settings).unwrap();
        assert_eq!(vm.control().pc(), code.len());
        assert_eq!(vm.scene_shake().unwrap().active(), operand == 0);
        assert_eq!(vm.scene_shake().unwrap().elapsed(), 16);
        assert_eq!(vm.advance_scene_shake(284), operand == 0);
        assert!(!vm.scene_shake().unwrap().active());
        assert!(!vm.advance_scene_shake(300));
    }
}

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
    for (repeats, mode) in [(0, 0), (0, 1), (-1, 0)] {
        let code = shake_code(repeats, 0.3, mode);
        let p = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
        let result = vm.step_scene_shake(TransitionSettings {
            speed: 0,
            first_tick_cap: 16,
        });
        if repeats >= 0 && mode == 0 {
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

#[test]
fn blocking_shake_releases_only_after_its_clock_event_is_consumed() {
    let code = shake_code(0, 0.3, 2);
    let program = NativeProgram::decode(&code, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    vm.step_scene_shake(TransitionSettings {
        speed: 0,
        first_tick_cap: 16,
    })
    .unwrap();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForSceneShake
    );
    assert!(!vm.consume_scene_shake_completion());
    assert!(!vm.advance_scene_shake(16));
    assert!(!vm.advance_scene_shake(283));
    assert!(vm.advance_scene_shake(1));
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForSceneShake
    );
    assert!(vm.consume_scene_shake_completion());
    assert!(!vm.consume_scene_shake_completion());
    assert!(!vm.has_pending_shake_wait());
}

#[test]
fn native_repeat_clock_preserves_boundary_draw_and_completes_once() {
    // Original 463FF0 -> 515AF0 / 428830, followed through completion.
    // Each row contains delta, elapsed, running, and event-14 emission.
    for (repeats, duration, cap, frames) in [
        (
            1,
            0.3,
            16,
            &[
                (16, 16, true, false),
                (283, 299, true, false),
                (1, 300, true, false),
                (0, 300, true, false),
                (1, 1, true, false),
                (298, 299, true, false),
                (1, 300, false, true),
                (1000, 300, false, false),
            ][..],
        ),
        (
            1,
            0.3,
            16,
            &[
                (16, 16, true, false),
                (584, 300, true, false),
                (0, 300, true, false),
                (1, 300, false, true),
            ][..],
        ),
        (
            1,
            0.3,
            16,
            &[
                (16, 16, true, false),
                (985, 101, true, false),
                (299, 300, false, true),
            ][..],
        ),
        (
            2,
            0.3,
            16,
            &[
                (16, 16, true, false),
                (584, 300, true, false),
                (1, 1, true, false),
                (299, 300, false, true),
            ][..],
        ),
        (
            1,
            0.0,
            0,
            &[
                (1, 0, true, false),
                (1, 1, true, false),
                (1, 1, true, false),
                (0, 1, true, false),
                (1, 1, false, true),
            ][..],
        ),
        (
            i16::MAX,
            0.0,
            16,
            &[
                (0, 0, true, false),
                (32768, 1, true, false),
                (0, 1, true, false),
                (1, 1, false, true),
            ][..],
        ),
    ] {
        let code = shake_code(repeats, duration, 0);
        let program = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        assert_eq!(
            vm.step_scene_shake(TransitionSettings {
                speed: 0,
                first_tick_cap: cap
            })
            .unwrap(),
            ScriptStepOutcome::Control(StepOutcome::Advanced {
                from: 0,
                to: 26,
                opcode: 0x67
            }),
        );
        for &(delta, elapsed, running, event) in frames {
            assert_eq!(vm.advance_scene_shake(delta), event);
            let shake = vm.scene_shake().unwrap();
            assert_eq!(shake.elapsed(), elapsed);
            assert_eq!(shake.active(), running);
            let mut random = [0, 19].into_iter();
            assert_eq!(
                shake.draw_offset(2, || random.next().unwrap()),
                running.then_some([-10.0, 9.0])
            );
        }
    }
}

#[test]
fn blocking_repeat_waits_through_the_exact_end_of_the_first_cycle() {
    let code = shake_code(1, 0.35, 2);
    let program = NativeProgram::decode(&code, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    vm.step_scene_shake(TransitionSettings {
        speed: 0,
        first_tick_cap: 16,
    })
    .unwrap();
    for (delta, elapsed) in [(16, 16), (334, 350), (1, 1), (348, 349)] {
        assert!(!vm.advance_scene_shake(delta));
        assert_eq!(vm.scene_shake().unwrap().elapsed(), elapsed);
        assert!(!vm.consume_scene_shake_completion());
        assert_eq!(
            vm.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForSceneShake
        );
    }
    assert!(vm.advance_scene_shake(1));
    assert!(vm.consume_scene_shake_completion());
    assert!(!vm.consume_scene_shake_completion());
}

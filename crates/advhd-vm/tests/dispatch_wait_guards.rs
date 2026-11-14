use advhd_vm::parallel::ParallelExecutionError;
use advhd_vm::*;

const SHAKE_SETTINGS: TransitionSettings = TransitionSettings {
    speed: 0,
    first_tick_cap: 16,
};
const TIMER_SETTINGS: TimerSettings = TimerSettings {
    speed: 0,
    fast: false,
};

fn blocking_shake() -> Vec<u8> {
    let mut body = vec![0x67, 3, 2, 0, 0];
    for parameter in [0.016f32, 20.0, 20.0, 0.0, 0.0] {
        body.extend(parameter.to_le_bytes());
    }
    body.push(2);
    body
}

fn decode_name(bytes: &[u8]) -> Result<Vec<u16>, ()> {
    Ok(bytes.iter().copied().map(u16::from).collect())
}

#[test]
fn timer_dispatch_waits_for_shake_acknowledgment() {
    let mut body = blocking_shake();
    let timer_pc = body.len();
    body.extend(b"\x11timer\0\0");
    body.extend(1.0f32.to_le_bytes());
    let program = NativeProgram::decode(&body, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
    vm.step_scene_shake(SHAKE_SETTINGS).unwrap();

    assert_eq!(
        vm.step_timer(decode_name, TIMER_SETTINGS).unwrap(),
        ScriptStepOutcome::WaitingForSceneShake
    );
    assert_eq!(vm.control().pc(), timer_pc);
    assert!(vm.timers().iter().next().is_none());

    assert!(vm.advance_scene_shake(16));
    assert_eq!(
        vm.step_timer(decode_name, TIMER_SETTINGS).unwrap(),
        ScriptStepOutcome::WaitingForSceneShake
    );
    assert_eq!(vm.control().pc(), timer_pc);
    assert!(vm.consume_scene_shake_completion());
    vm.step_timer(decode_name, TIMER_SETTINGS).unwrap();
    assert_eq!(vm.control().pc(), body.len());
    assert!(vm.timers().iter().next().is_some());
}

#[test]
fn movie_load_leaves_host_and_scene_untouched_while_shake_waits() {
    let mut body = blocking_shake();
    let movie_pc = body.len();
    body.extend(b"\x35movie\0OP.cmv\0\x01\x01\x01");
    let program = NativeProgram::decode(&body, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
    let mut scene: SceneState<StandardGraphic<()>, ()> = Default::default();
    vm.step_scene_shake(SHAKE_SETTINGS).unwrap();

    let mut prepares = 0;
    let mut prepare = |_: &[u16], _: bool| {
        prepares += 1;
        Ok(())
    };
    assert_eq!(
        vm.step_movie_load(&mut scene, decode_name, &mut prepare)
            .unwrap(),
        ScriptStepOutcome::WaitingForSceneShake
    );
    assert_eq!(vm.control().pc(), movie_pc);
    assert!(scene.layer_order().is_empty());

    assert!(vm.advance_scene_shake(16));
    assert!(vm.consume_scene_shake_completion());
    vm.step_movie_load(&mut scene, decode_name, &mut prepare)
        .unwrap();
    assert_eq!(prepares, 1);
    assert_eq!(vm.control().pc(), body.len());
}

#[test]
fn movie_play_distinguishes_existing_timer_wait_from_host_cancellation() {
    let mut body = b"\x35movie\0OP.cmv\0\x01\x01\x01\x11timer\0\0".to_vec();
    body.extend(0.016f32.to_le_bytes());
    body.extend(b"\x12timer\0\0\0");
    let movie_pc = body.len();
    body.extend(b"\x3amovie\0\0\x01");
    let program = NativeProgram::decode(&body, 4).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
    let mut scene: SceneState<StandardGraphic<()>, ()> = Default::default();
    vm.step_movie_load(&mut scene, decode_name, |_, _| Ok(()))
        .unwrap();
    vm.step_timer(decode_name, TIMER_SETTINGS).unwrap();
    vm.step_timer(decode_name, TIMER_SETTINGS).unwrap();

    let mut plays = 0;
    let mut cancel = |_: &mut (), _: u8| {
        plays += 1;
        Ok(false)
    };
    assert!(matches!(
        vm.step_movie_play(&mut scene, decode_name, &mut cancel),
        Err(GraphicsStepError::MoviePlayBlocked {
            wait: ScriptStepOutcome::WaitingForTimer,
        })
    ));
    assert_eq!(vm.control().pc(), movie_pc);

    assert_eq!(vm.advance_timers(16), 1);
    assert_eq!(vm.consume_timer_events(), 1);
    assert!(!vm
        .step_movie_play(&mut scene, decode_name, &mut cancel)
        .unwrap());
    assert_eq!(plays, 1);
    assert_eq!(vm.control().pc(), movie_pc);
    assert!(vm
        .step_movie_play(&mut scene, decode_name, |_, _| Ok(true))
        .unwrap());
    assert_eq!(vm.control().pc(), body.len());
}

#[test]
fn parallel_registration_rejects_pending_root_shake() {
    let mut body = blocking_shake();
    let parallel_pc = body.len();
    let child_pc = parallel_pc + 9;
    body.push(0xe6);
    body.extend(((child_pc + 1) as u32).to_le_bytes());
    body.extend(((child_pc + 2) as u32).to_le_bytes());
    body.extend([0xff, 0xff, 0xff]);
    let program = NativeProgram::decode(&body, 5).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
    vm.step_scene_shake(SHAKE_SETTINGS).unwrap();

    assert!(vm.parallel_wait_pending());
    assert!(matches!(
        vm.begin_parallel(),
        Err(ParallelExecutionError::UnsupportedContext { pc }) if pc == parallel_pc
    ));
    assert!(!vm.parallel_active());
    assert_eq!(vm.control().pc(), parallel_pc);

    assert!(vm.advance_scene_shake(16));
    assert!(vm.consume_scene_shake_completion());
    vm.begin_parallel().unwrap();
    assert_eq!(vm.control().pc(), child_pc + 2);
}

#[test]
fn runners_stop_at_blocking_shake_until_its_completion_is_consumed() {
    let mut body = blocking_shake();
    let shake_end = body.len();
    body.push(0x71);
    let program = NativeProgram::decode(&body, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 0);
    let mut scene = SceneState::<(), ()>::default();
    vm.step_scene_shake(SHAKE_SETTINGS).unwrap();

    let mut attempts = 0;
    let blocked = vm.run(
        4,
        |_| None,
        |trace| {
            attempts += 1;
            assert_eq!(trace.before.pc, shake_end);
            assert_eq!(trace.after.pc, shake_end);
            assert_eq!(trace.result, Ok(ScriptStepOutcome::WaitingForSceneShake));
        },
    );
    assert_eq!(blocked.steps, 0);
    assert_eq!(blocked.stop, RunStop::WaitingForSceneShake);
    assert_eq!(attempts, 1);

    assert!(vm.advance_scene_shake(16));
    assert_eq!(vm.run_with_scene(&mut scene, 4, |_| None, |_| {}), blocked);
    assert!(vm.consume_scene_shake_completion());
    let resumed = vm.run_with_scene(&mut scene, 4, |_| None, |_| {});
    assert_eq!(resumed.steps, 1);
    assert_eq!(resumed.stop, RunStop::AtEndOfBody);
    assert_eq!(vm.control().pc(), body.len());
}

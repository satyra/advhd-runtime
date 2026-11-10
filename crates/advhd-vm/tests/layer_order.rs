use advhd_vm::*;
fn name(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn scene(names: &str) -> SceneState<usize, ()> {
    let mut scene = SceneState::default();
    for (index, n) in names.split(',').enumerate() {
        assert!(scene
            .insert_layer(
                name(n),
                SceneLayer {
                    associated_name: name("kept"),
                    payload: index
                }
            )
            .is_ok());
    }
    scene.take_dirty();
    scene
}
fn code(patterns: &[&str]) -> Vec<u8> {
    let mut code = vec![0x3f, patterns.len() as u8];
    for p in patterns {
        code.extend_from_slice(p.as_bytes());
        code.push(0);
    }
    code
}
fn limits() -> StringLimits {
    StringLimits {
        max_expansions: 128,
        max_units: 32768,
    }
}
#[test]
fn original_sort_and_original_regex_observations() {
    for line in include_str!("../../../tests/compatibility/ws2-layer-order-evidence.txt").lines() {
        let fields: Vec<_> = line.split('|').collect();
        let patterns: Vec<_> = if fields[1].is_empty() {
            vec![]
        } else {
            fields[1].split(',').collect()
        };
        let code = code(&patterns);
        let program = NativeProgram::decode(&code, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
        let mut scene = scene(fields[0]);
        vm.step_layer_order(
            &mut scene,
            |b| Ok::<_, ()>(b.iter().map(|&v| u16::from(v)).collect()),
            limits(),
        )
        .unwrap();
        assert_eq!(
            scene.layer_order(),
            fields[2].split(',').map(name).collect::<Vec<_>>(),
            "{line}"
        );
        assert_eq!(scene.take_dirty(), fields[3] == "1");
        for (index, n) in fields[0].split(',').enumerate() {
            let layer = scene.layer(&name(n)).unwrap();
            assert_eq!(layer.payload, index);
            assert_eq!(layer.associated_name, name("kept"));
        }
        assert_eq!(vm.control().pc(), code.len());
    }
}
#[test]
fn unsupported_regex_is_atomic_but_single_layer_takes_native_early_return() {
    let code = code(&["b", "a.*"]);
    let program = NativeProgram::decode(&code, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut scene = scene("a,b");
    assert!(matches!(
        vm.step_layer_order(
            &mut scene,
            |b| Ok::<_, ()>(b.iter().map(|&v| v as u16).collect()),
            limits()
        ),
        Err(LayerOrderError::UnsupportedPattern { pc: 0, index: 1 })
    ));
    assert_eq!(vm.control().pc(), 0);
    assert_eq!(scene.layer_order(), [name("a"), name("b")]);
    assert!(!scene.take_dirty());
    let mut single = SceneState::<(), ()>::default();
    assert!(single
        .insert_layer(
            name("a"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    vm.step_layer_order(
        &mut single,
        |b| Ok::<_, ()>(b.iter().map(|&v| v as u16).collect()),
        limits(),
    )
    .unwrap();
    assert_eq!(vm.control().pc(), code.len());
}

#[test]
fn capture_wait_blocks_sort_then_named_pattern_is_expanded() {
    let mut bytes = b"\x6e@sort\0b\0\x64\0".to_vec();
    bytes.extend(code(&["@sort"]));
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut scene = scene("a,b");
    let decode = |b: &[u8]| Ok::<_, ()>(b.iter().map(|&v| v as u16).collect());
    vm.step_named_string(decode, limits()).unwrap();
    let ScriptStepOutcome::SceneCaptureRequested(request) = vm.step(|_| None).unwrap() else {
        panic!("expected capture")
    };
    let before = vm.control().pc();
    let outcome = vm
        .step_layer_order(
            &mut scene,
            |_| -> Result<Vec<u16>, ()> { panic!("must not decode while waiting") },
            limits(),
        )
        .unwrap();
    assert!(!matches!(outcome, ScriptStepOutcome::Control(_)));
    assert_eq!(vm.control().pc(), before);
    assert_eq!(scene.layer_order(), [name("a"), name("b")]);
    vm.scene_captured(request.id).unwrap();
    vm.step_layer_order(&mut scene, decode, limits()).unwrap();
    assert_eq!(scene.layer_order(), [name("b"), name("a")]);
}
#[test]
fn empty_literal_matches_all_in_reverse_name_order() {
    let code = code(&[""]);
    let program = NativeProgram::decode(&code, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut scene = scene("c,a,b");
    vm.step_layer_order(
        &mut scene,
        |b| Ok::<_, ()>(b.iter().map(|&v| v as u16).collect()),
        limits(),
    )
    .unwrap();
    assert_eq!(scene.layer_order(), [name("c"), name("b"), name("a")]);
    assert!(!scene.take_dirty());
}

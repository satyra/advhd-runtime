use advhd_vm::{
    NamedSceneEvent, NativeControlVm, NativeProgram, NativeScriptVm, SceneLayer, SceneState,
    ScriptStepOutcome, SessionError, StepOutcome,
};
use std::{cell::RefCell, rc::Rc};
struct Resource(&'static str, Rc<RefCell<Vec<&'static str>>>);
impl Drop for Resource {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}
fn name(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn layer(
    id: &'static str,
    associated: &str,
    log: &Rc<RefCell<Vec<&'static str>>>,
) -> SceneLayer<Resource> {
    SceneLayer {
        associated_name: name(associated),
        payload: Resource(id, log.clone()),
    }
}
#[test]
fn wildcard_releases_owned_layers_once_and_preserves_unrelated_events_and_capture() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let capture = Resource("capture", log.clone());
    let mut scene = SceneState::default();
    assert!(scene.insert_layer(name("b"), layer("b", "a", &log)).is_ok());
    assert!(scene.insert_layer(name("a"), layer("a", "", &log)).is_ok());
    for (kind, target, id) in [
        (5, "a", "named"),
        (6, "*", "transition"),
        (7, "*", "cancel"),
    ] {
        scene.push_event(NamedSceneEvent {
            kind,
            name: name(target),
            payload: Resource(id, log.clone()),
        });
    }
    scene.take_dirty();
    scene.clear_all_layers();
    assert_eq!(*log.borrow(), ["a", "b", "cancel"]);
    assert!(scene.layer_order().is_empty());
    assert!(scene.layer(&name("a")).is_none());
    assert_eq!(
        scene.events().iter().map(|e| e.kind).collect::<Vec<_>>(),
        [5, 6]
    );
    assert!(scene.take_dirty());
    assert!(!scene.take_dirty());
    scene.clear_all_layers();
    assert_eq!(*log.borrow(), ["a", "b", "cancel"]);
    drop(capture);
    assert_eq!(log.borrow().last(), Some(&"capture"));
}
#[test]
fn association_scan_is_exact_single_pass_and_events_are_a_separate_phase() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut scene = SceneState::default();
    for (id, associated) in [
        ("child", "root"),
        ("grandchild", "child"),
        ("case", "Root"),
        ("literal", "*"),
    ] {
        assert!(scene
            .insert_layer(name(id), layer(id, associated, &log))
            .is_ok());
    }
    scene.push_event(NamedSceneEvent {
        kind: 10,
        name: name("child"),
        payload: Resource("event", log.clone()),
    });
    let removed = scene.remove_associated_layers(&name("root"));
    assert_eq!(removed, [name("child")]);
    assert_eq!(*log.borrow(), ["child"]);
    assert!(scene.layer(&name("grandchild")).is_some());
    assert!(scene.layer(&name("case")).is_some());
    assert_eq!(scene.events().len(), 1);
    for item in removed {
        scene.cancel_layer_events(&item);
    }
    assert_eq!(*log.borrow(), ["child", "event"]);
    assert_eq!(
        scene.remove_associated_layers(&name("*")),
        [name("literal")]
    );
}
#[test]
fn scene_step_executes_wildcard_and_rejects_unverified_selectors_without_mutation() {
    let program = NativeProgram::decode(b"\x37*\0\x37a.\0", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut scene: SceneState<(), ()> = SceneState::default();
    assert!(scene
        .insert_layer(
            name("a"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::Control(StepOutcome::Advanced {
            from: 0,
            to: 3,
            opcode: 0x37
        })
    );
    assert!(scene.layer_order().is_empty());
    assert!(scene
        .insert_layer(
            name("b"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None),
        Err(SessionError::UnsupportedLayerSelector { pc: 3 })
    );
    assert_eq!(vm.control().pc(), 3);
    assert_eq!(scene.layer_order(), [name("b")]);
}
#[test]
fn pending_capture_prevents_clear_and_preserves_call_return() {
    let caller = NativeProgram::decode(b"\x04sub\0", 10).unwrap();
    let callee = NativeProgram::decode(b"\x64\0\x37*\0\x05", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&caller, vec![], 0).unwrap(), 8);
    let mut scene: SceneState<(), ()> = SceneState::default();
    assert!(scene
        .insert_layer(
            name("a"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    vm.step_with_scene(&mut scene, |_| Some(&callee)).unwrap();
    let ScriptStepOutcome::SceneCaptureRequested(request) =
        vm.step_with_scene(&mut scene, |_| None).unwrap()
    else {
        panic!()
    };
    assert!(matches!(
        vm.step_with_scene(&mut scene, |_| None).unwrap(),
        ScriptStepOutcome::WaitingForSceneCapture(_)
    ));
    assert_eq!(scene.layer_order().len(), 1);
    vm.scene_captured(request.id).unwrap();
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(scene.layer_order().is_empty());
    assert_eq!(vm.depth(), 1);
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert_eq!(vm.depth(), 0);
    assert_eq!(vm.control().pc(), 5);
}

#[test]
fn scene_runner_traces_clear_and_obeys_budget() {
    use advhd_vm::{RunStop, RuntimeRequirement};
    let program = NativeProgram::decode(b"\x37*\0\x37other.\0", 10).unwrap();
    assert_eq!(
        program
            .runtime_requirements()
            .map(|r| r.requirement)
            .collect::<Vec<_>>(),
        [
            RuntimeRequirement::SceneStateHost,
            RuntimeRequirement::UnsupportedLayerSelector
        ]
    );
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut scene: SceneState<(), ()> = Default::default();
    let mut pcs = Vec::new();
    assert_eq!(
        vm.run_with_scene(&mut scene, 0, |_| None, |_| panic!())
            .stop,
        RunStop::BudgetExhausted
    );
    assert!(!scene.take_dirty());
    let result = vm.run_with_scene(
        &mut scene,
        1,
        |_| None,
        |t| pcs.push((t.before.pc, t.after.pc)),
    );
    assert_eq!((result.steps, result.stop), (1, RunStop::BudgetExhausted));
    assert_eq!(pcs, [(0, 3)]);
    let result = vm.run_with_scene(
        &mut scene,
        1,
        |_| None,
        |t| pcs.push((t.before.pc, t.after.pc)),
    );
    assert_eq!(result.steps, 0);
    assert_eq!(
        result.stop,
        RunStop::Blocked(SessionError::UnsupportedLayerSelector { pc: 3 })
    );
    assert_eq!(pcs, [(0, 3), (3, 3)]);
}

#[test]
fn duplicate_layer_keeps_original_resource_and_order() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut scene: SceneState<Resource, ()> = Default::default();
    assert!(scene
        .insert_layer(name("same"), layer("original", "", &log))
        .is_ok());
    let rejected = scene
        .insert_layer(name("same"), layer("duplicate", "", &log))
        .err()
        .unwrap();
    assert!(log.borrow().is_empty());
    assert_eq!(scene.layer_order(), [name("same")]);
    drop(rejected);
    assert_eq!(*log.borrow(), ["duplicate"]);
    scene.clear_all_layers();
    assert_eq!(*log.borrow(), ["duplicate", "original"]);
}

#[test]
fn literal_clear_searches_names_but_cancels_only_exact_selector_events() {
    let p = NativeProgram::decode(b"\x37st09\0", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut scene = SceneState::default();
    for id in ["st09", "xxst09yy", "ST09", "st01"] {
        assert!(scene.insert_layer(name(id), layer(id, "", &log)).is_ok());
        scene.push_event(NamedSceneEvent {
            kind: 7,
            name: name(id),
            payload: (),
        });
    }
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert_eq!(scene.layer_order(), [name("ST09"), name("st01")]);
    assert_eq!(*log.borrow(), ["st09", "xxst09yy"]);
    assert_eq!(
        scene
            .events()
            .iter()
            .map(|e| e.name.clone())
            .collect::<Vec<_>>(),
        [name("xxst09yy"), name("ST09"), name("st01")]
    );
}
#[test]
fn named_clear_with_associations_remains_explicitly_unsupported() {
    let p = NativeProgram::decode(b"\x37root\0", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 8);
    let mut scene: SceneState<(), ()> = SceneState::default();
    assert!(scene
        .insert_layer(
            name("child"),
            SceneLayer {
                associated_name: name("root"),
                payload: ()
            }
        )
        .is_ok());
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None),
        Err(SessionError::UnsupportedLayerSelector { pc: 0 })
    );
    assert_eq!(scene.layer_order(), [name("child")]);
    assert_eq!(vm.control().pc(), 0);
}

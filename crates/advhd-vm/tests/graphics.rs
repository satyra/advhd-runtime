use advhd_vm::*;
use std::{cell::RefCell, rc::Rc};
struct Resource(usize, Rc<RefCell<Vec<usize>>>);
impl Drop for Resource {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}
#[derive(Default)]
struct Host {
    loads: usize,
    dropped: Rc<RefCell<Vec<usize>>>,
    load_error: bool,
    query_error: bool,
    mos: bool,
    notices: Vec<bool>,
    selected_parts: Vec<i16>,
}
fn wide(b: &[u8]) -> Vec<u16> {
    b.iter().map(|&x| u16::from(x)).collect()
}
fn identity(b: &[u8]) -> GraphicIdentity {
    GraphicIdentity {
        archive: wide(b"a.arc"),
        resource: wide(b),
    }
}
impl GraphicsHost for Host {
    type Payload = Resource;
    type Error = &'static str;
    fn decode_layer_name(&mut self, name: &[u8]) -> Result<Vec<u16>, Self::Error> {
        Ok(wide(name))
    }
    fn resolve(
        &mut self,
        layer_name: &[u16],
        resource_name: &[u16],
    ) -> Result<ResolvedGraphic, Self::Error> {
        Ok(ResolvedGraphic {
            layer_name: layer_name.to_vec(),
            identity: GraphicIdentity {
                archive: wide(b"a.arc"),
                resource: resource_name.to_vec(),
            },
        })
    }
    fn create_standard(
        &mut self,
        _: &GraphicIdentity,
        _: bool,
        _: u8,
    ) -> Result<Resource, Self::Error> {
        if self.load_error {
            return Err("load");
        };
        self.loads += 1;
        Ok(Resource(self.loads, self.dropped.clone()))
    }
    fn has_mos(&mut self, _: &GraphicIdentity) -> Result<bool, Self::Error> {
        if self.query_error {
            Err("query")
        } else {
            Ok(self.mos)
        }
    }
    fn notify_mos(&mut self, present: bool) {
        self.notices.push(present);
    }
}
const LIMITS: StringLimits = StringLimits {
    max_expansions: 128,
    max_units: 32768,
};
const STATE: GraphicsHostState = GraphicsHostState {
    capture_object_present: false,
    notification_enabled: true,
};

#[test]
fn standard_resource_names_expand_before_host_routing_and_reuse() {
    let bytes = b"\x6e@layer\0a\0\x6e@image\0bg_day.png\0\x33@layer\0@image\0\x01\x02\x33a\0BG_DAY.PNG\0\x00\x09";
    let program = NativeProgram::decode(bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut host = Host::default();
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    for _ in 0..2 {
        vm.step_named_string(|b| Ok::<_, ()>(wide(b)), LIMITS)
            .unwrap();
    }
    let pc = vm.location().pc;
    assert!(matches!(
        vm.step_with_graphics(
            &mut scene,
            &mut host,
            STATE,
            StringLimits {
                max_expansions: 0,
                max_units: 0
            },
            |_| None
        ),
        Err(GraphicsStepError::Name(NamedStringError::LengthLimit))
    ));
    assert_eq!(vm.location().pc, pc);
    assert_eq!(host.loads, 0);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    let layer = scene.layer(&wide(b"a")).unwrap();
    assert_eq!(layer.payload.identity.resource, wide(b"BG_DAY.PNG"));
    assert!(layer.payload.enabled);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(host.loads, 1);
    assert_eq!(scene.layer(&wide(b"a")).unwrap().payload.option, 9);
    assert!(scene.layer(&wide(b"a")).unwrap().payload.enabled);
}

#[test]
fn named_character_parts_reach_the_existing_pna_layer() {
    let bytes = b"\x34a\0one.pna\0\x01\x01\x6e@REF\0a\0\x39@REF\0\x02\x01\x02\x03\0\x07\0";
    let program = NativeProgram::decode(bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut host = Host::default();
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    vm.step_pna_graphics(&mut scene, &mut host, STATE, LIMITS)
        .unwrap();
    vm.step_named_string(|b| Ok::<_, ()>(wide(b)), LIMITS)
        .unwrap();
    vm.step_character_parts(&mut scene, &mut host, STATE, LIMITS)
        .unwrap();
    assert_eq!(host.selected_parts, [3, 7]);
    assert_eq!(scene.layer(&wide(b"a")).unwrap().payload.payload.0, 2);
    assert_eq!(*host.dropped.borrow(), [1]);
    assert_eq!(vm.location().pc, bytes.len());
}

#[test]
fn graphic_properties_and_effects_resolve_field6_named_layers() {
    let mut bytes = b"\x33a\0image\0\x01\x01\x6e@REF\0a\0\x46@REF\0\0\0\0".to_vec();
    for value in [33f32, 44., 55., 66.] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(b"\x45@REF\0\0\0");
    for value in [0f32, 1., 2., 3.] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(b"\x42@REF\0\0\0\x43@REF\0");
    let program = NativeProgram::decode(&bytes, 16).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&program, vec![], vec![777.; 4], 0).unwrap(),
        4,
    );
    let mut host = Host::default();
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    vm.step_named_string(|b| Ok::<_, ()>(wide(b)), LIMITS)
        .unwrap();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.vectors[0],
        [33., 44., 55.]
    );
    let pc = vm.location().pc;
    assert!(matches!(
        vm.step_with_graphics(
            &mut scene,
            &mut host,
            STATE,
            StringLimits {
                max_expansions: 0,
                max_units: 0
            },
            |_| None
        ),
        Err(GraphicsStepError::Name(NamedStringError::LengthLimit))
    ));
    assert_eq!(vm.location().pc, pc);
    assert_eq!(vm.control().numbers(), [777.; 4]);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(vm.control().numbers(), [33., 44., 55., 777.]);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.effects,
        [LayerEffect::Monochrome]
    );
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert!(scene.layer(&wide(b"a")).unwrap().payload.effects.is_empty());
}
#[test]
fn reuse_preserves_payload_enabled_association_and_events_replacement_keeps_slot() {
    let p = NativeProgram::decode(
        b"\x33a\0one.png\0\x01\x02\x33a\0one.png\0\x00\x09\x33a\0two.png\0\x00\x03",
        10,
    )
    .unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    assert!(scene
        .insert_layer(
            wide(b"before"),
            SceneLayer {
                associated_name: vec![],
                payload: StandardGraphic {
                    secondary_mask: None,
                    secondary_mask_offset: [0.0; 2],
                    source_rect: None,
                    kind: GraphicKind::Standard,
                    pna: None,
                    animations: Default::default(),
                    identity: identity(b"b.png"),
                    enabled: true,
                    option: 0,
                    association_mode: 0,
                    vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                    color: [1.0; 4],
                    effects: Vec::new(),
                    payload: Resource(98, host.dropped.clone())
                }
            }
        )
        .is_ok());
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    scene.push_event(NamedSceneEvent {
        kind: 5,
        name: wide(b"a"),
        payload: (),
    });
    scene.take_dirty();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(host.loads, 1);
    assert!(host.dropped.borrow().is_empty());
    assert_eq!(scene.events().len(), 1);
    assert!(!scene.take_dirty());
    let a = &scene.layer(&wide(b"a")).unwrap().payload;
    assert!(a.enabled);
    assert_eq!(a.option, 9);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(scene.layer_order(), [wide(b"before"), wide(b"a")]);
    assert_eq!(*host.dropped.borrow(), [1]);
    assert!(scene.events().is_empty());
    assert!(scene.take_dirty());
    assert!(!scene.layer(&wide(b"a")).unwrap().payload.enabled);
    assert_eq!(host.notices, [false, false, false]);
}
#[test]
fn replacement_preserves_association_and_failed_prepare_keeps_old_state() {
    let p = NativeProgram::decode(b"\x33a\0new.png\0\x01\x01", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut host = Host::default();
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    assert!(scene
        .insert_layer(
            wide(b"a"),
            SceneLayer {
                associated_name: wide(b"parent"),
                payload: StandardGraphic {
                    secondary_mask: None,
                    secondary_mask_offset: [0.0; 2],
                    source_rect: None,
                    kind: GraphicKind::Standard,
                    pna: None,
                    animations: Default::default(),
                    identity: identity(b"old.png"),
                    enabled: false,
                    option: 7,
                    association_mode: 19,
                    vectors: [[0.0; 3], [0.0; 3], [1.0; 3]],
                    color: [1.0; 4],
                    effects: Vec::new(),
                    payload: Resource(99, host.dropped.clone())
                }
            }
        )
        .is_ok());
    scene.take_dirty();
    host.load_error = true;
    assert!(matches!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
        Err(GraphicsStepError::Host("load"))
    ));
    host.load_error = false;
    host.query_error = true;
    assert!(matches!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
        Err(GraphicsStepError::Host("query"))
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(!scene.take_dirty());
    assert_eq!(*host.dropped.borrow(), [1]);
    assert!(host.notices.is_empty());
    host.query_error = false;
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    let a = scene.layer(&wide(b"a")).unwrap();
    assert_eq!(a.associated_name, wide(b"parent"));
    assert_eq!(a.payload.association_mode, 19);
    assert_eq!(*host.dropped.borrow(), [1, 99]);
}
#[test]
fn notification_matches_all_native_capture_mos_enabled_branches() {
    // Observed callback payloads, in the same order as the original-x86
    // cases in ws2-graphics-notification-evidence.json.
    let expected: &[&[bool]] = &[&[], &[false], &[], &[true], &[], &[], &[], &[true]];
    let mut case = 0;
    for capture in [false, true] {
        for mos in [false, true] {
            for enabled in [false, true] {
                let p = NativeProgram::decode(b"\x33a\0b\0\x01\x01", 10).unwrap();
                let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
                let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
                let mut host = Host {
                    mos,
                    ..Default::default()
                };
                vm.step_with_graphics(
                    &mut scene,
                    &mut host,
                    GraphicsHostState {
                        capture_object_present: capture,
                        notification_enabled: enabled,
                    },
                    LIMITS,
                    |_| None,
                )
                .unwrap();
                assert_eq!(host.notices, expected[case]);
                case += 1;
            }
        }
    }
}

#[test]
fn vector_updates_validate_all_indirect_inputs_before_writing() {
    let mut bytes = b"\x33a\0one.png\0\x01\x01\x46a\0".to_vec();
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.push(0x90);
    for value in [0.9f32, 2.0, 3.0, 99.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&p, vec![], vec![7.0], 0).unwrap(),
        2,
    );
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
        Err(GraphicsStepError::Session(SessionError::Control(
            VmError::IndirectNumberIndexOutOfBounds { .. }
        )))
    ));
    assert_eq!(vm.control().pc(), pc);
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.vectors[2],
        [1.0; 3]
    );
    // The unused fourth value still undergoes native indirect resolution.
    bytes.truncate(bytes.len() - 4);
    bytes.extend_from_slice(&0.0f32.to_le_bytes());
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&p, vec![], vec![7.0], pc).unwrap(),
        2,
    );
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.vectors[2],
        [7.0, 2.0, 3.0]
    );
}

#[test]
fn native_single_layer_order_early_return_does_not_enable_general_ordering() {
    let p = NativeProgram::decode(b"\x3f\x01anything\0", 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene: SceneState<(), ()> = Default::default();
    assert!(scene
        .insert_layer(
            wide(b"a"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    scene.take_dirty();
    vm.step_with_scene(&mut scene, |_| None).unwrap();
    assert!(!scene.take_dirty());
    assert!(scene
        .insert_layer(
            wide(b"b"),
            SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    assert_eq!(
        vm.step_with_scene(&mut scene, |_| None),
        Err(SessionError::UnsupportedLayerOrder { pc: 0, layers: 2 })
    );
    assert_eq!(vm.control().pc(), 0);
    assert_eq!(scene.layer_order(), [wide(b"a"), wide(b"b")]);
}

#[test]
fn direct_vectors_match_original_native_memory_bits() {
    for line in
        include_str!("../../../tests/compatibility/ws2-graphics-vector-evidence.txt").lines()
    {
        let values: Vec<u32> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let mut body = b"\x33a\0image\0\x01\x01\x46a\0".to_vec();
        body.extend_from_slice(&(values[0] as u16).to_le_bytes());
        body.push(0);
        for v in &values[1..5] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        let p = NativeProgram::decode(&body, 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
        let mut host = Host::default();
        let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
        let bits: Vec<_> = scene
            .layer(&wide(b"a"))
            .unwrap()
            .payload
            .vectors
            .iter()
            .flatten()
            .map(|v| v.to_bits())
            .collect();
        assert_eq!(bits, &values[5..]);
    }
}

#[test]
fn read_vectors_match_native_bits_and_ordered_alias_writes() {
    for line in
        include_str!("../../../tests/compatibility/ws2-graphics-read-vector-evidence.txt").lines()
    {
        let v: Vec<u32> = line
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let mut bytes = b"\x45a\0".to_vec();
        bytes.extend_from_slice(&(v[0] as u16).to_le_bytes());
        for bits in &v[4..8] {
            bytes.extend_from_slice(&bits.to_le_bytes());
        }
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(
            NativeControlVm::with_numbers(&p, vec![], vec![99.0; 8], 0).unwrap(),
            2,
        );
        let mut host = Host::default();
        let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
        let mut vectors = [[0.0; 3]; 3];
        vectors[v[0] as usize] = [
            f32::from_bits(v[1]),
            f32::from_bits(v[2]),
            f32::from_bits(v[3]),
        ];
        assert!(scene
            .insert_layer(
                wide(b"a"),
                SceneLayer {
                    associated_name: vec![],
                    payload: StandardGraphic {
                        secondary_mask: None,
                        secondary_mask_offset: [0.0; 2],
                        source_rect: None,
                        kind: GraphicKind::Standard,
                        pna: None,
                        animations: Default::default(),
                        identity: identity(b"image"),
                        enabled: true,
                        option: 0,
                        association_mode: 0,
                        vectors,
                        color: [1.0; 4],
                        effects: Vec::new(),
                        payload: Resource(0, host.dropped.clone()),
                    }
                }
            )
            .is_ok());
        scene.take_dirty();
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
        assert_eq!(
            vm.control()
                .numbers()
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
            v[8..]
        );
        assert_eq!(vm.control().pc(), bytes.len());
        assert_eq!(host.loads, 0);
        assert!(!scene.take_dirty()); // no layer mutation; native global redraw flag is separate
    }
}

#[test]
fn color_property_copies_four_values_and_reads_destinations_in_order() {
    let mut bytes = b"\x33a\0one.png\0\x01\x01\x46a\0\x06\x00\xf0".to_vec();
    for index in [0.0f32, 1.0, 2.0, 3.0] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    bytes.extend_from_slice(b"\x45a\0\x06\x00");
    for index in [4.0f32, 5.0, 5.0, 6.0] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    bytes.extend_from_slice(b"\x33a\0one.png\0\x01\x01\x33a\0two.png\0\x01\x01");
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut numbers = vec![0.0; 7];
    let color = [0.25f32, 0.5, -0.0, 0.75];
    numbers[..4].copy_from_slice(&color);
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&program, vec![], numbers, 0).unwrap(),
        2,
    );
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(scene.layer(&wide(b"a")).unwrap().payload.color, [1.0; 4]);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    let graphic = &scene.layer(&wide(b"a")).unwrap().payload;
    assert_eq!(graphic.color.map(f32::to_bits), color.map(f32::to_bits));
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(vm.control().numbers()[4], color[0]);
    assert_eq!(vm.control().numbers()[5].to_bits(), color[2].to_bits());
    assert_eq!(vm.control().numbers()[6], color[3]);
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(
        scene
            .layer(&wide(b"a"))
            .unwrap()
            .payload
            .color
            .map(f32::to_bits),
        color.map(f32::to_bits)
    );
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    let graphic = &scene.layer(&wide(b"a")).unwrap().payload;
    assert_eq!(graphic.color, [1.0; 4]);
}

#[test]
fn read_vector_validates_unused_destination_even_when_layer_missing() {
    for fourth in [8.0f32, -1.0, f32::NAN, f32::INFINITY] {
        let mut bytes = b"\x45absent\0\x00\x00".to_vec();
        for value in [1.0f32, 2.0, 3.0, fourth] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let p = NativeProgram::decode(&bytes, 10).unwrap();
        let mut vm = NativeScriptVm::new(
            NativeControlVm::with_numbers(&p, vec![], vec![99.0; 8], 0).unwrap(),
            2,
        );
        let mut host = Host::default();
        let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
        assert!(matches!(
            vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
            Err(GraphicsStepError::Session(SessionError::Control(_)))
        ));
        assert_eq!(vm.control().pc(), 0);
        assert_eq!(vm.control().numbers(), [99.0; 8]);
    }
    let mut bytes = b"\x45absent\0\xff\xff".to_vec();
    for value in [1.0f32, 2.0, 3.0, 4.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let p = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&p, vec![], vec![99.0; 8], 0).unwrap(),
        2,
    );
    let mut host = Host::default();
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(vm.control().pc(), bytes.len());
    assert_eq!(vm.control().numbers(), [99.0; 8]);
}

#[test]
fn standard_graphic_reuse_preserves_running_animation_replacement_drops_it() {
    let mut bytes = b"\x33a\0one.png\0\x01\x01\x47a\0effect\0\x01\0\x00\x00".to_vec();
    for value in [10.0f32, 20.0, 0.0, 0.0, 1.0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0i16.to_le_bytes());
    bytes.extend(0.0f32.to_le_bytes());
    bytes.extend(b"\x48a\0effect\0\0\0\0\0\0\x33a\0one.png\0\x00\x02\x33a\0two.png\0\x01\x01");
    let program = NativeProgram::decode(&bytes, 10).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 2);
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    for _ in 0..2 {
        vm.step_animation(&mut scene, |name| Ok::<_, ()>(wide(name)), || Ok(()))
            .unwrap();
    }
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert!(scene
        .layer(&wide(b"a"))
        .unwrap()
        .payload
        .animations
        .contains(&wide(b"effect")));
    assert_eq!(vm.advance_animations(&mut scene, 100, 100, -1), 0);
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.vectors[0],
        [1.0, 2.0, 0.0]
    );
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert!(!scene
        .layer(&wide(b"a"))
        .unwrap()
        .payload
        .animations
        .contains(&wide(b"effect")));
    assert_eq!(vm.advance_animations(&mut scene, 1000, 1000, -1), 0);
    assert_eq!(
        scene.layer(&wide(b"a")).unwrap().payload.vectors[0],
        [0.0; 3]
    );
}

impl PnaGraphicsHost for Host {
    fn resolve_pna(&mut self, _: &[u16], resource: &[u16]) -> Result<GraphicIdentity, Self::Error> {
        Ok(GraphicIdentity {
            archive: wide(b"a.arc"),
            resource: resource.to_vec(),
        })
    }
    fn create_pna(
        &mut self,
        id: &GraphicIdentity,
        enabled: bool,
        option: u8,
    ) -> Result<Resource, Self::Error> {
        self.create_standard(id, enabled, option)
    }
}
impl PnaCharacterHost for Host {
    fn prepare_character_parts(
        &mut self,
        id: &GraphicIdentity,
        _: &Resource,
        indices: &[i16],
    ) -> Result<Resource, Self::Error> {
        self.selected_parts = indices.to_vec();
        self.create_standard(id, true, 1)
    }
}
const STRING_LIMITS: StringLimits = StringLimits {
    max_expansions: 128,
    max_units: 32768,
};

#[test]
fn pna_named_creation_reuse_and_cross_kind_replacement() {
    let bytes = b"\x6e@layer\0a\0\x6e@image\0one.pna\0\x34@layer\0@image\0\x01\x02\x51@layer\0track\0\x00\x00\x00\x00\x00\x00\x00\x34a\0ONE.PNA\0\x00\x09\x33a\0ONE.PNA\0\x00\x03\x34a\0ONE.PNA\0\x01\x04";
    let p = NativeProgram::decode(bytes, 20).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    for _ in 0..2 {
        vm.step_named_string(|b| Ok::<_, ()>(wide(b)), STRING_LIMITS)
            .unwrap();
    }
    vm.step_pna_graphics(&mut scene, &mut host, STATE, STRING_LIMITS)
        .unwrap();
    let a = wide(b"a");
    assert_eq!(scene.layer(&a).unwrap().payload.kind, GraphicKind::Pna);
    assert_eq!(
        scene.layer(&a).unwrap().payload.identity.resource,
        wide(b"ONE.PNA")
    );
    assert_eq!(host.loads, 1);
    assert!(scene.take_dirty());
    vm.step_pna_key(&mut scene, |b| Ok::<_, ()>(wide(b)), STRING_LIMITS)
        .unwrap();
    vm.step_pna_graphics(&mut scene, &mut host, STATE, STRING_LIMITS)
        .unwrap();
    let layer = scene.layer(&a).unwrap();
    assert!(layer.payload.enabled); // unchanged on reuse
    assert_eq!(layer.payload.option, 9);
    assert_eq!(
        layer
            .payload
            .pna
            .as_ref()
            .unwrap()
            .track(&wide(b"track"))
            .unwrap()
            .keys()
            .len(),
        1
    );
    assert_eq!(host.loads, 1);
    assert!(!scene.take_dirty());
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert_eq!(scene.layer(&a).unwrap().payload.kind, GraphicKind::Standard);
    assert_eq!(host.loads, 2); // same names, different native type: replace
    vm.step_pna_graphics(&mut scene, &mut host, STATE, STRING_LIMITS)
        .unwrap();
    assert_eq!(scene.layer(&a).unwrap().payload.kind, GraphicKind::Pna);
    assert_eq!(host.loads, 3);
    assert!(scene
        .layer(&a)
        .unwrap()
        .payload
        .pna
        .as_ref()
        .unwrap()
        .track(&wide(b"track"))
        .is_none());
    assert_eq!(*host.dropped.borrow(), [1, 2]);
    assert_eq!(scene.layer_order(), &[a]);
    assert_eq!(host.notices, [false; 4]);
    assert_eq!(vm.control().pc(), bytes.len());
}

#[test]
fn pna_failure_preserves_existing_layer_pc_and_notifications() {
    for query_error in [false, true] {
        let p =
            NativeProgram::decode(b"\x33a\0one.png\0\x01\x02\x34a\0two.pna\0\x00\x03", 10).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 2);
        let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
        let mut host = Host::default();
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
        let pc = vm.control().pc();
        scene.take_dirty();
        host.load_error = !query_error;
        host.query_error = query_error;
        assert!(vm
            .step_pna_graphics(&mut scene, &mut host, STATE, STRING_LIMITS)
            .is_err());
        assert_eq!(vm.control().pc(), pc);
        assert_eq!(
            scene.layer(&wide(b"a")).unwrap().payload.kind,
            GraphicKind::Standard
        );
        assert!(!scene.take_dirty());
        assert_eq!(host.notices, [false]);
    }
}

#[test]
fn layer_effects_append_in_order_and_clear_without_replacing_image() {
    let program = NativeProgram::decode(
        b"\x33st01\0one.png\0\x01\x01\x42st01\0\0\0\x42st01\0\0\0\x43st01\0\x42st01\0\x01\0\x42st01\0\x10\0\x42st01\0\x11\0",
        10,
    )
    .unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    let name = wide(b"st01");
    for count in [0, 1, 2, 0] {
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
        assert_eq!(
            scene.layer(&name).unwrap().payload.effects,
            vec![LayerEffect::Monochrome; count]
        );
    }
    for _ in 0..2 {
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
    }
    assert_eq!(
        scene.layer(&name).unwrap().payload.effects,
        [LayerEffect::Inverse, LayerEffect::PositionMap]
    );
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
        Err(GraphicsStepError::UnsupportedLayerEffect { id: 17, .. })
    ));
    assert_eq!(vm.control().pc(), pc);
    assert_eq!(host.loads, 1);
}

#[test]
fn scene_effects_keep_duplicates_across_layer_clear_and_reject_unknown_ids() {
    let program =
        NativeProgram::decode(b"\x3d\x02\0\x3d\x02\0\x3d\x03\0\x37*\0\x3e\x3d\xff\xff", 10)
            .unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
    let mut scene: SceneState<StandardGraphic<Resource>, ()> = Default::default();
    let mut host = Host::default();
    for _ in 0..4 {
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
            .unwrap();
    }
    assert_eq!(
        scene.effects(),
        &[
            LayerEffect::BlurHorizontal,
            LayerEffect::BlurHorizontal,
            LayerEffect::BlurVertical
        ]
    );
    vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None)
        .unwrap();
    assert!(scene.effects().is_empty());
    let pc = vm.control().pc();
    assert!(matches!(
        vm.step_with_graphics(&mut scene, &mut host, STATE, LIMITS, |_| None),
        Err(GraphicsStepError::UnsupportedSceneEffect { id: -1, .. })
    ));
    assert_eq!(vm.control().pc(), pc);
}

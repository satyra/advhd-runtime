use advhd_vm::*;

#[test]
fn scene_checkpoint_retains_layers_order_associations_events_and_dirty_bit() {
    let mut scene: SceneState<Vec<u8>, Vec<u8>> = SceneState::default();
    assert!(scene
        .insert_layer(
            vec![65],
            SceneLayer {
                associated_name: vec![66],
                payload: vec![1, 2]
            }
        )
        .is_ok());
    assert!(scene
        .insert_layer(
            vec![66],
            SceneLayer {
                associated_name: vec![],
                payload: vec![3]
            }
        )
        .is_ok());
    scene.push_event(NamedSceneEvent {
        kind: 5,
        name: vec![42],
        payload: vec![4],
    });
    let mut saved = scene.clone();
    assert!(scene.take_dirty());
    scene.clear_all_layers();
    assert!(scene.events().is_empty());
    assert_eq!(saved.layer_order(), [vec![65], vec![66]]);
    assert_eq!(saved.layer(&[65]).unwrap().associated_name, [66]);
    assert_eq!(saved.layer(&[65]).unwrap().payload, [1, 2]);
    assert_eq!(saved.events()[0].payload, [4]);
    assert!(saved.take_dirty());
    assert!(!saved.take_dirty());
    saved.remove_associated_layers(&[66]);
    assert_eq!(saved.layer_order(), [vec![66]]);
    assert!(scene.layer_order().is_empty());
}

#[test]
fn in_flight_animation_checkpoint_preserves_increment_accumulator() {
    let mut animation = OneShotAnimationScalar::new(AnimationCurve::Linear, 20.0, 100, 0, 100);
    assert_eq!(animation.advance(25), 5.0);
    let mut saved = animation.clone();
    assert_eq!(animation.advance(75), 15.0);
    assert_eq!(saved.accumulated(), 5.0);
    assert_eq!(saved.advance(25), 5.0);
    assert_eq!(saved.advance(50), 10.0);
    assert_eq!(saved.accumulated(), animation.accumulated());
}

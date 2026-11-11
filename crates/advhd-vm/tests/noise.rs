use advhd_script::native_noise::{parse_noise_remove, NoiseParameters};
use advhd_vm::noise::{sample_film_texture, NamedEffect, NamedEffects, NoiseStepError};
use advhd_vm::{NativeControlVm, NativeProgram, NativeScriptVm};
fn code() -> Vec<u8> {
    let mut code = b"\x56rain01\0\x05\x01\0".to_vec();
    for value in [0.0f32, 0., 0., 0., 0., 0., 1., 1., 1., 1., 0.] {
        code.extend(value.to_le_bytes());
    }
    code.push(1);
    for value in [0.8f32, 1., 500., 5.] {
        code.extend(value.to_le_bytes());
    }
    code.extend(b"\x01\0\0bg01\0\0\0bg01\0\0");
    code.extend(0f32.to_le_bytes());
    code
}
fn name(b: &[u8]) -> Vec<u16> {
    b.iter().map(|b| *b as u16).collect()
}
#[test]
fn all_fields_layout_and_boundaries() {
    let code = code();
    let p = NoiseParameters::parse(&code[1..]).unwrap();
    assert_eq!(code.len(), 92);
    assert_eq!(p.name, b"rain01");
    assert_eq!(p.kind, 5);
    assert_eq!(p.subtype, 1);
    assert_eq!(p.unused_vector, [1.; 3]);
    assert_eq!(p.opacity, 1.);
    assert_eq!((p.minimum, p.maximum, p.granularity), (0.8, 1., [500., 5.]));
    assert_eq!(
        (p.first_index, p.first_layer, p.second_index, p.second_layer),
        (0, &b"bg01"[..], 0, &b"bg01"[..])
    );
    for length in 0..code.len() - 1 {
        assert!(NoiseParameters::parse(&code[1..=length]).is_err());
    }
    assert_eq!(parse_noise_remove(b"rain01\0").unwrap(), b"rain01");
    assert!(parse_noise_remove(b"rain01").is_err());
    assert!(parse_noise_remove(b"rain01\0x").is_err());
}
#[test]
fn create_replace_remove_and_missing_remove_advance_without_wait() {
    let create = code();
    let mut code = create.clone();
    let mut replacement = create;
    replacement[47..51].copy_from_slice(&0.3f32.to_le_bytes());
    code.extend(&replacement);
    code.extend(b"\x5crain01\0\x5crain01\0");
    let program = NativeProgram::decode(&code, 8).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut effects = NamedEffects::default();
    vm.step_noise(&mut effects, name).unwrap();
    assert_eq!(vm.control().pc(), 92);
    assert_eq!(effects.effects().len(), 1);
    vm.step_noise(&mut effects, name).unwrap();
    assert_eq!(vm.control().pc(), 184);
    assert_eq!(effects.effects().len(), 1);
    let NamedEffect::Noise(effect) = &effects.effects()[&name(b"rain01")] else {
        panic!("expected a noise effect");
    };
    assert_eq!(effect.opacity, 0.3);
    vm.step_noise(&mut effects, name).unwrap();
    assert_eq!(vm.control().pc(), 192);
    assert!(effects.effects().is_empty());
    vm.step_noise(&mut effects, name).unwrap();
    assert_eq!(vm.control().pc(), 200);
    assert!(effects.effects().is_empty());
}
#[test]
fn unsupported_configuration_preserves_pc_and_map() {
    let mut code = code();
    code[8] = 4;
    let program = NativeProgram::decode(&code, 2).unwrap();
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let mut effects = NamedEffects::default();
    assert!(matches!(
        vm.step_noise(&mut effects, name),
        Err(NoiseStepError::UnsupportedParameters { pc: 0, operands })
            if operands == code[1..92]
    ));
    assert_eq!(vm.control().pc(), 0);
    assert!(effects.effects().is_empty());
}
#[test]
fn normalized_linear_clamp_uses_texel_centers() {
    let pixels = [0, 255, 255, 0];
    assert_eq!(sample_film_texture(&pixels, [2, 2], [0., 0.]), 0.);
    assert_eq!(sample_film_texture(&pixels, [2, 2], [1., 0.]), 1.);
    assert_eq!(sample_film_texture(&pixels, [2, 2], [0.5, 0.5]), 0.5);
    assert_eq!(sample_film_texture(&pixels, [2, 2], [0.25, 0.25]), 0.);
}

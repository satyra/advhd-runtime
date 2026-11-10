use advhd_vm::*;
#[derive(Default)]
struct Host {
    reject_context: bool,
    reject_start: bool,
    calls: Vec<&'static str>,
    numeric: Vec<u32>,
}
impl BgmHost for Host {
    type Error = &'static str;
    fn decode_slot(&mut self, b: &[u8]) -> Result<Vec<u16>, Self::Error> {
        Ok(b.iter().map(|&v| v as u16).collect())
    }
    fn resolve_resource_name(&mut self, b: &[u8]) -> Result<Vec<u16>, Self::Error> {
        self.decode_slot(b)
    }
    fn configuration_volume(&mut self, _: &[u16]) -> Result<i32, Self::Error> {
        Ok(80)
    }
    fn same_resource(&mut self, _: &[u16], _: &[u16]) -> Result<bool, Self::Error> {
        panic!("28 must not use 1E reuse")
    }
    fn resolve_archive(&mut self, _: &[u16], _: &[u16]) -> Result<Vec<u16>, Self::Error> {
        self.calls.push("route");
        Ok(vec![])
    }
    fn update_volume(&mut self, _: &[u16], _: i32, _: i16) -> Result<(), Self::Error> {
        panic!("not 1E")
    }
    fn start(&mut self, _: &[u16], _: &[u16], _: &[u16], _: BgmStart) -> Result<(), Self::Error> {
        panic!("not 1E")
    }
}
impl SoundHost for Host {
    fn prepare_unassociated_sound(&mut self, _: &[u16], _: &[u16]) -> Result<(), Self::Error> {
        self.calls.push("context");
        if self.reject_context {
            Err("context")
        } else {
            Ok(())
        }
    }
    fn start_unassociated_sound(
        &mut self,
        _: &[u16],
        _: &[u16],
        _: &[u16],
        p: SoundStart,
    ) -> Result<(), Self::Error> {
        self.calls.push("start");
        if self.reject_start {
            return Err("start");
        }
        self.numeric = vec![
            p.configuration_volume as u32,
            p.level as u32,
            p.repeats as u32,
            p.first_nonzero as u32,
            p.first_ticks as u32,
            p.second_ticks as u32,
            p.control_a as u32,
            p.control_b as u32,
            p.control_u8 as u32,
            p.control_u32,
        ];
        Ok(())
    }
}
fn body(v: &[i64]) -> Vec<u8> {
    let mut b = b"\x28slot\0clip\0".to_vec();
    b.extend((v[0] as u32).to_le_bytes());
    b.extend((v[1] as u32).to_le_bytes());
    for &n in &v[2..4] {
        b.extend((n as i16).to_le_bytes());
    }
    b.push(v[4] as u8);
    for &n in &v[5..7] {
        b.extend((n as i16).to_le_bytes());
    }
    b.push(v[7] as u8);
    b.extend((v[8] as u32).to_le_bytes());
    b
}
#[test]
fn sound_handler_numeric_transforms_match_native_and_wait_stays_unsupported() {
    for line in include_str!("../../../tests/compatibility/ws2-sound-handler-evidence.txt").lines()
    {
        let v: Vec<i64> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let b = body(&v);
        let p = NativeProgram::decode(&b, 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
        let mut h = Host::default();
        let result = vm.step_sound(&mut h);
        if v[4] != 0 {
            assert!(matches!(result, Err(SoundError::UnsupportedWait { .. })));
            assert!(h.calls.is_empty());
            assert_eq!(vm.control().pc(), 0);
        } else {
            result.unwrap();
            assert_eq!(
                h.numeric,
                v[9..19].iter().map(|&v| v as u32).collect::<Vec<_>>()
            );
            assert_eq!(h.calls, ["route", "context", "start"]);
            assert_eq!(vm.control().pc(), b.len());
        }
    }
}
#[test]
fn context_and_device_failures_do_not_commit_or_advance() {
    let b = body(&[0, 0, 0, 10, 0, 0, 0, 1, 0]);
    let p = NativeProgram::decode(&b, 1).unwrap();
    for reject_context in [false, true] {
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
        let mut h = Host {
            reject_context,
            reject_start: !reject_context,
            ..Default::default()
        };
        assert!(vm.step_sound(&mut h).is_err());
        assert_eq!(vm.control().pc(), 0);
        assert!(h.numeric.is_empty());
        assert_eq!(h.calls.contains(&"start"), !reject_context);
    }
}

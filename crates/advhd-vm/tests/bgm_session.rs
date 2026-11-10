use advhd_vm::*;

#[derive(Default)]
struct Host {
    reuse: bool,
    fail: bool,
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
        self.calls.push("query");
        Ok(self.reuse)
    }
    fn resolve_archive(&mut self, _: &[u16], _: &[u16]) -> Result<Vec<u16>, Self::Error> {
        self.calls.push("route");
        Ok(vec![])
    }
    fn update_volume(&mut self, _: &[u16], volume: i32, level: i16) -> Result<(), Self::Error> {
        self.calls.push("volume");
        self.numeric = vec![volume as u32, level as u32, 0];
        if self.fail {
            Err("backend")
        } else {
            Ok(())
        }
    }
    fn start(&mut self, _: &[u16], _: &[u16], _: &[u16], p: BgmStart) -> Result<(), Self::Error> {
        self.calls.push("start");
        self.numeric = vec![
            p.configuration_volume as u32,
            p.level as u32,
            p.first_positive as u32,
            p.first_ticks as u32,
            p.control_i16 as u32,
            p.second_ticks as u32,
            p.control_u8 as u32,
            p.control_u32,
        ];
        if self.fail {
            Err("backend")
        } else {
            Ok(())
        }
    }
}
fn body(v: &[i64]) -> Vec<u8> {
    let mut b = b"\x1eslot\0clip\0".to_vec();
    b.extend((v[1] as u32).to_le_bytes());
    b.extend((v[2] as u32).to_le_bytes());
    b.extend((v[3] as i16).to_le_bytes());
    b.extend((v[4] as i16).to_le_bytes());
    b.push(v[5] as u8);
    b.extend((v[6] as u32).to_le_bytes());
    b
}
#[test]
fn native_bgm_handler_calls_and_error_pc_match() {
    for line in include_str!("../../../tests/compatibility/ws2-bgm-handler-evidence.txt").lines() {
        let v: Vec<i64> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let b = body(&v);
        let program = NativeProgram::decode(&b, 1).unwrap();
        for fail in [false, true] {
            let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
            let mut host = Host {
                reuse: v[0] != 0,
                fail,
                ..Default::default()
            };
            let result = vm.step_bgm(&mut host);
            assert_eq!(result.is_err(), fail);
            assert_eq!(vm.control().pc(), if fail { 0 } else { b.len() });
            assert_eq!(
                host.numeric,
                v[7..].iter().map(|&n| n as u32).collect::<Vec<_>>()
            );
            assert_eq!(
                host.calls,
                if host.reuse {
                    vec!["query", "volume"]
                } else {
                    vec!["query", "route", "start"]
                }
            );
        }
    }
}
#[test]
fn invalid_levels_and_time_stop_without_start_reuse_ignores_time() {
    for level in [-1, 11] {
        let b = body(&[0, 0, 0, -1, level, 1, 0]);
        let p = NativeProgram::decode(&b, 1).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
        let mut h = Host::default();
        assert!(matches!(
            vm.step_bgm(&mut h),
            Err(BgmError::InvalidLevel { .. })
        ));
        assert!(h.calls.is_empty());
        assert_eq!(vm.control().pc(), 0);
    }
    let b = body(&[0, f32::NAN.to_bits() as i64, 0, -1, 10, 1, 0]);
    let p = NativeProgram::decode(&b, 1).unwrap();
    for reuse in [false, true] {
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&p, vec![], 0).unwrap(), 1);
        let mut h = Host {
            reuse,
            ..Default::default()
        };
        let result = vm.step_bgm(&mut h);
        assert_eq!(result.is_ok(), reuse);
        assert!(!h.calls.contains(&"start"));
    }
}

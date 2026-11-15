//! Original Scene replay dispatch. Coordinates identify verified branches, not substitute scripts.
use crate::read_streamed_resource;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct SceneReplayLaunchPlan {
    pub selection: u8,
    pub script_archive: &'static str,
    pub script_resource: &'static str,
    pub mainmenu_entry_pc: usize,
    pub replay_entry_pc: usize,
    /// PC reached by the original story's flag127/number110 prologue.
    pub target_replay_pc: usize,
    /// Original tail transfer to EVRET, guarded by flag127 and number110.
    pub target_end_pc: usize,
    pub unlock_flag: u16,
}

#[derive(Debug, Clone, Copy)]
struct ReplayTarget {
    resource: &'static str,
    sha256: &'static str,
    entry: usize,
    end: usize,
}
const TARGETS: [ReplayTarget; 18] = [
    ReplayTarget {
        resource: "ANNA_1_07.ws2",
        sha256: "e78150f83e8ba6ca2373fbebc842b154e96c7a0423b18f61e02b6596e7470fa2",
        entry: 0x89D1,
        end: 0x1D27E,
    },
    ReplayTarget {
        resource: "ANNA_1_08.ws2",
        sha256: "1cb7acaf40986427e38faef5a2c43afe1862cce10b0b7e1d7e946ac9fcaf613b",
        entry: 0x7DA4,
        end: 0x18904,
    },
    ReplayTarget {
        resource: "ANNA_1_09.ws2",
        sha256: "4d74f0d0c7d87b45be892184520b5104058d255f471a176d3a57a92c42906a34",
        entry: 0xB7C6,
        end: 0x1BC2E,
    },
    ReplayTarget {
        resource: "ANNA_1_12.ws2",
        sha256: "04c395f97f3d7e57be4003fe69ace84998c755cda7bdd2f27db68b082b47f42c",
        entry: 0x248A,
        end: 0x15B1D,
    },
    ReplayTarget {
        resource: "IYO_08.ws2",
        sha256: "528b513ead20760b15a11b8bb651b8d8f77c7c5f8a83ea5fe0b00816b609a3eb",
        entry: 0x76,
        end: 0x14E77,
    },
    ReplayTarget {
        resource: "IYO_09.ws2",
        sha256: "dd89fc059d4fdc313a2a16b1a3a3bd30327e8ffae20099b4e6c0f2adf1cffde2",
        entry: 0xE020,
        end: 0x1D9E8,
    },
    ReplayTarget {
        resource: "IYO_10.ws2",
        sha256: "c1469ec4812aec64c002fdb801fb17aa79f96639380b614ab5e5dfbfe214241b",
        entry: 0x98B1,
        end: 0x1B564,
    },
    ReplayTarget {
        resource: "IYO_14.ws2",
        sha256: "8a2038d5eaa17c6d5784e8aa01d5e7f6f81f2fa02da65c6be07454cf62dd6c5f",
        entry: 0x439F,
        end: 0x14F64,
    },
    ReplayTarget {
        resource: "CLAIRE_01.ws2",
        sha256: "0d2ceb58f5b9a926b66f63b6a20138a8b4b95eeafae60d67b1848a1d94912526",
        entry: 0x1798E,
        end: 0x19929,
    },
    ReplayTarget {
        resource: "CLAIRE_06.ws2",
        sha256: "eb9a9d0a0accdc85b77c5acdf3c9378d79148bff5d194f66c45e178636a00143",
        entry: 0x38D,
        end: 0x1503A,
    },
    ReplayTarget {
        resource: "CLAIRE_08.ws2",
        sha256: "10468bfd0efe193b3377f78ab2ebc859b124f8c30942f23ca22a495e9bcca05d",
        entry: 0x1AEBB,
        end: 0x27748,
    },
    ReplayTarget {
        resource: "CLAIRE_09.ws2",
        sha256: "36910c836deb09c28f1ddc008e0a09a654f91b11cad726092fd4cce998400d01",
        entry: 0x7FAD,
        end: 0x15416,
    },
    ReplayTarget {
        resource: "CLAIRE_10.ws2",
        sha256: "6582291d3d3eedf6e394a808c1d21f38541ebe348dd6d2425b3090faef6e0beb",
        entry: 0xF12B,
        end: 0x17E8A,
    },
    ReplayTarget {
        resource: "CLAIRE_13.ws2",
        sha256: "7ee17eba318401e288cfaab0403f70f6202b695ea4c82a4be1ff144e7347d5a9",
        entry: 0xA68,
        end: 0x12EBD,
    },
    ReplayTarget {
        resource: "RIRI_10.ws2",
        sha256: "de05ea178965ab6e445d3f6ad5c5abcaf64c48378dc47620aecc8ce0ddb5cae3",
        entry: 0xE9CD,
        end: 0x20093,
    },
    ReplayTarget {
        resource: "RIRI_11.ws2",
        sha256: "fdbbcd4206e4e0e110caf0209c548a4edf46a4395cc82549da07d127ae1d11f9",
        entry: 0x81CA,
        end: 0x17421,
    },
    ReplayTarget {
        resource: "RIRI_13.ws2",
        sha256: "1e4c0ff8f3b2fb059d39d2419838d20ceade3199e35561f634e00cca9aa43d9b",
        entry: 0x9D71,
        end: 0x1EC74,
    },
    ReplayTarget {
        resource: "RIRI_16.ws2",
        sha256: "f87c904eaa9c4047f5be1463ce418cb1d2ac1fd23e12232717f8e75db1818470",
        entry: 0x269D,
        end: 0x1325C,
    },
];

fn verified(root: &Path, archive: &str, resource: &str, expected: &str) -> Result<Vec<u8>, String> {
    let (bytes, _) =
        read_streamed_resource(&root.join(archive), resource).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(format!("Unsupported Scene sample {archive}/{resource}"));
    }
    Ok(bytes)
}

/// Cold-title Scene profile: callers retain the complete initial permanent flag
/// snapshot and set numbers99=2 and 110=selection. MAINMENU sets flag127 itself.
/// No original Scene instruction clears the low flag/number ranges.
/// Lua closeGallery(2) enables DISABLEDATA before this launch.
pub fn scene_replay_launch_plan(
    root: &Path,
    selection: u8,
) -> Result<SceneReplayLaunchPlan, String> {
    if !(1..=18).contains(&selection) {
        return Err(format!("Unverified Scene selection {selection}"));
    }
    verified(
        root,
        "Script.arc",
        "ArcFileName.lua",
        "1d6fcbd7cb0757f6813d40ce19db9d596b3874bc2fbfff2a7e4bfbe48d69f160",
    )?;
    verified(
        root,
        "Script.arc",
        "LegacyGame.lua",
        "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba",
    )?;
    for (resource, sha) in [
        (
            "mainmenu.ws2",
            "e8c77b9914d2a4352f13c083485ca82846a7f833ba329b45e175a1eff4cc0945",
        ),
        (
            "REPLAY_EXE.ws2",
            "709380aaa9c397e9337dba7ac3b29d37841c6e1ea453490db9a2b436f45f5947",
        ),
        (
            "EVRET.ws2",
            "8085d9aceedd874bcabb35f4b99f54a31cbd64086b26192353f5457dcaf966cd",
        ),
        (
            "TITLE.ws2",
            "34671daac2b9934f5be3574762b21d529ce7521e757bf329f660164f317557ab",
        ),
    ] {
        verified(root, "Rio.arc", resource, sha)?;
    }
    let target = TARGETS[usize::from(selection - 1)];
    verified(root, "Rio1.arc", target.resource, target.sha256)?;
    Ok(SceneReplayLaunchPlan {
        selection,
        script_archive: "Rio1.arc",
        script_resource: target.resource,
        mainmenu_entry_pc: 0x29C,
        replay_entry_pc: 0,
        target_replay_pc: target.entry,
        target_end_pc: target.end,
        unlock_flag: 1099 + u16::from(selection),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use advhd_vm::{NativeControlVm, NativeProgram};

    fn body(root: &Path, archive: &str, resource: &str) -> Vec<u8> {
        let (raw, _) = read_streamed_resource(&root.join(archive), resource).unwrap();
        raw[..raw.len() - 8]
            .iter()
            .map(|v| v.rotate_right(2))
            .collect()
    }

    #[test]
    #[ignore = "requires original licensed Script.arc, Rio.arc and Rio1.arc"]
    fn original_eighteen_scene_dispatch_and_return_guards() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let main_body = body(root, "Rio.arc", "mainmenu.ws2");
        let main = NativeProgram::decode(&main_body, 1000).unwrap();
        let replay_body = body(root, "Rio.arc", "REPLAY_EXE.ws2");
        let replay = NativeProgram::decode(&replay_body, 1000).unwrap();
        let evret_body = body(root, "Rio.arc", "EVRET.ws2");
        let evret = NativeProgram::decode(&evret_body, 1000).unwrap();
        for selection in 1..=18 {
            let plan = scene_replay_launch_plan(root, selection).unwrap();
            let mut flags = vec![false; 4000];
            flags[3999] = true;
            let mut numbers = vec![0.0; 300];
            numbers[99] = 2.0;
            numbers[110] = f32::from(selection);
            numbers[10] = 17.0;
            let mut vm =
                NativeControlVm::with_numbers(&main, flags, numbers, plan.mainmenu_entry_pc)
                    .unwrap();
            for _ in 0..3 {
                vm.step().unwrap();
            }
            assert_eq!(vm.pc(), 0x2C0);
            assert!(vm.flags()[127] && vm.flags()[3999]);
            assert_eq!(vm.numbers()[10], 17.0, "Scene must not clear numbers");
            let flags = vm.flags().to_vec();
            let numbers = vm.numbers().to_vec();
            // The graphical prelude is verified separately by the shared runtime;
            // this control-only probe starts at the original dispatch after it.
            let mut route =
                NativeControlVm::with_numbers(&replay, flags.clone(), numbers.clone(), 0x48)
                    .unwrap();
            loop {
                let instruction = replay
                    .instructions()
                    .iter()
                    .find(|i| i.pc == route.pc())
                    .unwrap();
                if instruction.opcode == 7 {
                    assert_eq!(
                        instruction.operands,
                        plan.script_resource
                            .trim_end_matches(".ws2")
                            .as_bytes()
                            .iter()
                            .copied()
                            .chain([0])
                            .collect::<Vec<_>>()
                    );
                    break;
                }
                route.step().unwrap();
            }
            let story_body = body(root, plan.script_archive, plan.script_resource);
            let story = NativeProgram::decode(&story_body, 100_000).unwrap();
            for replay_enabled in [false, true] {
                let mut flags = flags.clone();
                flags[127] = replay_enabled;
                let mut start =
                    NativeControlVm::with_numbers(&story, flags.clone(), numbers.clone(), 0)
                        .unwrap();
                start.step().unwrap();
                if replay_enabled {
                    start.step().unwrap();
                    start.step().unwrap();
                }
                assert_eq!(
                    start.pc(),
                    if replay_enabled {
                        plan.target_replay_pc
                    } else {
                        0x25
                    }
                );
                let mut end = NativeControlVm::with_numbers(
                    &story,
                    flags,
                    numbers.clone(),
                    plan.target_end_pc - 32,
                )
                .unwrap();
                end.step().unwrap();
                if replay_enabled {
                    end.step().unwrap();
                }
                assert_eq!(
                    end.pc(),
                    if replay_enabled {
                        plan.target_end_pc
                    } else {
                        plan.target_end_pc + 7
                    }
                );
            }
            let mut exit =
                NativeControlVm::with_numbers(&evret, flags.clone(), numbers.clone(), 0).unwrap();
            exit.step().unwrap();
            assert_eq!(exit.pc(), 0x10);
            let mut back = NativeControlVm::with_numbers(&main, flags, numbers, 0x14).unwrap();
            for _ in 0..5 {
                back.step().unwrap();
            }
            assert_eq!(back.pc(), 0x22A);
            assert!(!back.flags()[127]);
        }
    }
}

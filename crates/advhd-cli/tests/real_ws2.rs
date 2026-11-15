use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use advhd_archive::{PayloadTransform, WillV2Archive};
use advhd_script::{DecodeErrorKind, Decoder, Footer8Envelope, Profile};

#[test]
#[ignore = "requires explicit game archive path; parameter diagnostics only, not effect execution"]
fn inspect_real_transition_parameters() {
    use advhd_script::native_effects::{prepare_mode, TimingPlan, TransitionParameters};
    let path = PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").expect("set ADVHD_ARCHIVE_PATH"));
    let bytes = read_archive(&path).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let (mut scripts, mut prepares, mut transitions, mut clears, mut starts, mut unsupported) =
        (0, 0, 0, 0, 0, 0);
    let mut modes = BTreeMap::new();
    let mut speeds = BTreeMap::new();
    for entry in archive.entries().iter().filter(|e| is_ws2(e.name())) {
        let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
        let body: Vec<_> = envelope
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
        scripts += 1;
        while let Some(i) = decoder.next_instruction().unwrap() {
            match i.opcode {
                0x64 => {
                    let _ = prepare_mode(i.operands[0]);
                    *modes.entry(i.operands[0]).or_insert(0) += 1;
                    prepares += 1;
                }
                0x65 => {
                    let p = TransitionParameters::parse(i.operands).unwrap();
                    transitions += 1;
                    for speed in [0, 1, 2] {
                        match p.timing_plan(speed) {
                            Ok(TimingPlan::Clear) => clears += 1,
                            Ok(TimingPlan::Start { .. }) => starts += 1,
                            Err(_) => unsupported += 1,
                        };
                        *speeds.entry(speed).or_insert(0) += 1;
                    }
                }
                _ => {}
            }
        }
    }
    assert!(scripts > 0 && prepares > 0 && transitions > 0);
    assert_eq!(unsupported, 0, "sample has unsupported timing inputs");
    println!("EFFECT_DIAGNOSTICS scripts={scripts} prepares={prepares} transitions={transitions} clear_plans={clears} start_plans={starts} unsupported={unsupported} raw_prepare_modes={modes:?} injected_speed_counts={speeds:?}");
}

#[test]
#[ignore = "requires explicit sample opening archive and entry; host completion events are injected"]
fn resume_real_opening_message_window() {
    use advhd_vm::{
        MessageWindowOperation, MessageWindowProgress, NativeControlVm, NativeProgram,
        NativeScriptVm, RunStop, SessionError, VmError,
    };
    let path = PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").expect("set ADVHD_ARCHIVE_PATH"));
    let name = env::var("ADVHD_REFERENCE_ENTRY").expect("set ADVHD_REFERENCE_ENTRY");
    let bytes = read_archive(&path).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entries: Vec<_> = archive
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| e.name().eq_ignore_ascii_case(&name))
        .collect();
    assert_eq!(entries.len(), 1);
    let (index, entry) = entries[0];
    let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
    let body: Vec<_> = envelope
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let program = NativeProgram::decode(&body, 1_000_000)
        .unwrap()
        .with_origin(format!("{}#{index}", path.display()));
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 8);
    let result = vm.run(100, |_| None, |_| {});
    assert_eq!(result.steps, 0);
    let RunStop::WaitingForMessageWindow(request) = result.stop else {
        panic!("opening changed: {result:?}")
    };
    assert_eq!(request.operation, MessageWindowOperation::Close);
    assert_eq!(request.raw, [0, 0]);
    assert_eq!(vm.run(100, |_| None, |_| {}).stop, result.stop);
    assert_eq!(vm.control().pc(), 0);
    assert_eq!(
        vm.message_window_applied(request.id, true).unwrap(),
        MessageWindowProgress::WaitingForEffect
    );
    assert_eq!(
        vm.message_window_effect_changed(request.id, false).unwrap(),
        MessageWindowProgress::Completed { from: 0, to: 3 }
    );
    let result = vm.run(100, |_| None, |_| {});
    let RunStop::WaitingForSceneCapture(capture) = result.stop else {
        panic!("expected opening scene capture: {result:?}")
    };
    assert_eq!(vm.control().pc(), 3);
    assert_eq!(vm.run(100, |_| None, |_| {}).stop, result.stop);
    let resumed = vm.scene_captured(capture.id).unwrap();
    assert_eq!((resumed.from, resumed.to), (3, 5));
    let result = vm.run(100, |_| None, |_| {});
    assert_eq!(
        result.stop,
        RunStop::Blocked(SessionError::Control(VmError::UnsupportedOpcode {
            pc: 5,
            opcode: 0x37
        }))
    );
    // Explicit synthetic scene: exercises real script execution and owned state
    // deletion, but is not a reconstruction of the original title-menu scene.
    let mut scene: advhd_vm::SceneState<(), ()> = Default::default();
    assert!(scene
        .insert_layer(
            vec![97],
            advhd_vm::SceneLayer {
                associated_name: vec![],
                payload: ()
            }
        )
        .is_ok());
    let result = vm.run_with_scene(&mut scene, 100, |_| None, |_| {});
    assert_eq!(result.steps, 1);
    assert!(scene.layer_order().is_empty());
    assert_eq!(
        result.stop,
        RunStop::Blocked(SessionError::Control(VmError::UnsupportedOpcode {
            pc: 8,
            opcode: 0x33
        }))
    );
    println!("OPENING window_request=close scene_capture=stage1 host_events=injected scene=synthetic clear_layers=executed resumed_pc=8 next_blocker=0x33 text_wait_reached=false rendered=false");
}

#[test]
#[ignore = "requires explicit archive path, reference entry name and external captured body"]
fn verify_explicit_archive_against_runtime_body() {
    use advhd_script::{audit_native_direct_transfers, TargetLocation};
    let path = PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").expect("set ADVHD_ARCHIVE_PATH"));
    let reference_name = env::var("ADVHD_REFERENCE_ENTRY").expect("set ADVHD_REFERENCE_ENTRY");
    let reference = read_archive(&PathBuf::from(
        env::var_os("ADVHD_REFERENCE_BODY").expect("set ADVHD_REFERENCE_BODY"),
    ))
    .unwrap();
    let bytes = read_archive(&path).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let (mut scripts, mut instructions, mut transfers, mut matches) = (0, 0, 0, 0);
    for entry in archive.entries().iter().filter(|e| is_ws2(e.name())) {
        let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
        let body: Vec<_> = envelope
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
        while decoder.next_instruction().unwrap().is_some() {
            instructions += 1;
        }
        let audit = audit_native_direct_transfers(&body, 1_000_000).unwrap();
        assert!(audit
            .transfers
            .iter()
            .all(|t| t.location == TargetLocation::InstructionStart));
        transfers += audit.transfers.len();
        scripts += 1;
        if entry.name().eq_ignore_ascii_case(&reference_name) {
            assert_eq!(body, reference);
            matches += 1;
        }
    }
    assert_eq!(matches, 1, "reference entry must be unambiguous");
    println!("EXPLICIT_ARCHIVE entries={} scripts={scripts} instructions={instructions} transfers={transfers} runtime_body_matches={matches}",archive.entries().len());
}

#[test]
#[ignore = "requires game archives; isolated calls with explicit sample name mapping, not gameplay"]
fn step_real_ws2_calls() {
    use advhd_vm::{
        NativeControlVm, NativeProgram, NativeScriptVm, ScriptStepOutcome, SessionError,
    };
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let mut bodies = Vec::new();
    for path in archive_paths(&directory).unwrap() {
        let bytes = read_archive(&path).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        for entry in archive.entries().iter().filter(|e| is_ws2(e.name())) {
            let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
            let body: Vec<u8> = envelope
                .encoded_body
                .iter()
                .map(|b| b.rotate_right(2))
                .collect();
            bodies.push((
                entry.name()[..entry.name().len() - 4].to_ascii_uppercase(),
                body,
            ));
        }
    }
    let programs: Vec<_> = bodies
        .iter()
        .map(|(_, body)| NativeProgram::decode(body, 1_000_000).unwrap())
        .collect();
    // Explicit test-fixture policy only. This does not specify native resource precedence.
    let mut names: BTreeMap<&[u8], usize> = BTreeMap::new();
    for (index, (name, body)) in bodies.iter().enumerate() {
        if let Some(&old) = names.get(name.as_bytes()) {
            assert_eq!(body, &bodies[old].1, "ambiguous sample basename");
        } else {
            names.insert(name.as_bytes(), index);
        }
    }
    let (mut calls, mut unresolved, mut empty_returns) = (0, 0, 0);
    for (index, (_, body)) in bodies.iter().enumerate() {
        let mut decoder = Decoder::new(body, Profile::AdvHd19910Candidate);
        while let Some(i) = decoder.next_instruction().unwrap() {
            if !matches!(i.opcode, 4 | 5) {
                continue;
            }
            let mut vm = NativeScriptVm::new(
                NativeControlVm::new(&programs[index], vec![], i.pc).unwrap(),
                1,
            );
            let result = vm.step(|name| {
                names
                    .get(name.to_ascii_uppercase().as_slice())
                    .map(|&n| &programs[n])
            });
            if i.opcode == 5 {
                assert_eq!(result, Err(SessionError::EmptyStack { pc: i.pc }));
                empty_returns += 1;
            } else if result == Err(SessionError::MissingTarget { pc: i.pc }) {
                assert_eq!(vm.control().pc(), i.pc);
                assert_eq!(vm.depth(), 0);
                unresolved += 1;
            } else {
                assert_eq!(
                    result,
                    Ok(ScriptStepOutcome::Called {
                        from: i.pc,
                        return_pc: i.next_pc
                    })
                );
                assert_eq!(vm.control().pc(), 0);
                assert_eq!(vm.depth(), 1);
                calls += 1;
            }
        }
    }
    assert!(calls > 0 && empty_returns > 0);
    println!(
        "CALLS resolved={calls} unresolved={unresolved} isolated_empty_returns={empty_returns}"
    );
}

#[test]
#[ignore = "requires game archives in ADVHD_SAMPLE_DIR"]
fn inspect_real_ws2_raw_footer_boundaries() {
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let paths = archive_paths(&directory).unwrap();
    let (mut scripts, mut body_bytes, mut ends_ff, mut nonzero_footer) = (0, 0, 0, 0);
    for path in paths {
        let bytes = read_archive(&path).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        for (index, entry) in archive.entries().iter().enumerate() {
            if !is_ws2(entry.name()) {
                continue;
            }
            let raw = entry.payload(PayloadTransform::Raw);
            let envelope = Footer8Envelope::split_raw(&raw)
                .unwrap_or_else(|error| panic!("{path:?} entry={index}: {error}"));
            scripts += 1;
            body_bytes += envelope.encoded_body.len();
            ends_ff += usize::from(
                envelope
                    .encoded_body
                    .last()
                    .is_some_and(|b| b.rotate_right(2) == 0xFF),
            );
            nonzero_footer += usize::from(envelope.footer_words_le() != [0, 0]);
        }
    }
    assert!(scripts > 0, "no WS2 entries found");
    println!("FOOTER scripts={scripts} body_bytes={body_bytes} ends_ff={ends_ff} nonzero_footer={nonzero_footer}");
}

const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Default)]
struct Counts {
    archives: usize,
    scripts: usize,
    completed: usize,
    partial: usize,
    unknown: usize,
    truncated: usize,
    unterminated: usize,
    instructions: usize,
    opcodes: BTreeMap<u8, usize>,
}

impl std::fmt::Display for Counts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "archives={} scripts={} completed={} partial={} unknown={} truncated={} unterminated={} instructions={}",
            self.archives, self.scripts, self.completed, self.partial, self.unknown,
            self.truncated, self.unterminated, self.instructions)
    }
}

fn archive_paths(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for item in fs::read_dir(directory)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("arc"))
        {
            paths.push(path);
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

fn read_archive(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if size > MAX_ARCHIVE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("archive exceeds {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_ARCHIVE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("archive exceeds {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    Ok(bytes)
}

fn is_ws2(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ws2"))
}

#[test]
#[ignore = "requires game archives in ADVHD_SAMPLE_DIR"]
fn decode_real_ws2_scripts_with_candidate_profile() {
    scan_real_scripts(Profile::DarthFly19Candidate);
}

#[test]
#[ignore = "requires game archives in ADVHD_SAMPLE_DIR"]
fn decode_real_ws2_native_body() {
    scan_real_scripts(Profile::AdvHd19910Candidate);
}

fn scan_real_scripts(profile: Profile) {
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let archives = archive_paths(&directory)
        .unwrap_or_else(|error| panic!("cannot list sample ARC files: {error}"));
    assert!(
        !archives.is_empty(),
        "ADVHD_SAMPLE_DIR has no ARC files <= 1 GiB"
    );

    let mut counts = Counts {
        archives: archives.len(),
        ..Counts::default()
    };
    let mut log = format!("WS2 Rust structural scan: profile={profile:?}\n");
    for path in &archives {
        let archive_name = path.file_name().unwrap().to_string_lossy();
        let bytes = read_archive(path).unwrap_or_else(|error| panic!("{archive_name:?}: {error}"));
        let archive = WillV2Archive::parse(&bytes)
            .unwrap_or_else(|error| panic!("{archive_name:?}: {error}"));
        for (entry_index, entry) in archive.entries().iter().enumerate() {
            if !is_ws2(entry.name()) {
                continue;
            }
            counts.scripts += 1;
            let payload = match profile {
                Profile::DarthFly19Candidate => entry.payload(PayloadTransform::RotateRight2),
                Profile::AdvHd19910Candidate => {
                    let raw = entry.payload(PayloadTransform::Raw);
                    let envelope = Footer8Envelope::split_raw(&raw).unwrap();
                    std::borrow::Cow::Owned(
                        envelope
                            .encoded_body
                            .iter()
                            .map(|b| b.rotate_right(2))
                            .collect(),
                    )
                }
            };
            let byte_len = payload.len();
            let mut decoder = Decoder::new(&payload, profile);
            let mut instructions = 0;
            let mut failure = None;
            loop {
                match decoder.next_instruction() {
                    Ok(Some(instruction)) => {
                        instructions += 1;
                        counts.instructions += 1;
                        *counts.opcodes.entry(instruction.opcode).or_default() += 1;
                    }
                    Ok(None) => break,
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            match failure {
                None => {
                    counts.completed += 1;
                    writeln!(log, "script archive={archive_name:?} entry={entry_index} bytes={byte_len} instructions={instructions} status=complete").unwrap();
                }
                Some(error) => {
                    counts.partial += 1;
                    let kind = match error.kind {
                        DecodeErrorKind::UnknownOpcode
                        | DecodeErrorKind::UnknownNestedOpcode { .. } => {
                            counts.unknown += 1;
                            "unknown"
                        }
                        DecodeErrorKind::Truncated { .. } => {
                            counts.truncated += 1;
                            "truncated"
                        }
                        DecodeErrorKind::UnterminatedString { .. } => {
                            counts.unterminated += 1;
                            "unterminated"
                        }
                    };
                    let context = error
                        .context()
                        .iter()
                        .map(|byte| format!("{byte:02X}"))
                        .collect::<String>();
                    writeln!(log, "script archive={archive_name:?} entry={entry_index} profile={profile:?} bytes={byte_len} instructions={instructions} status=partial kind={kind} pc=0x{:X} opcode={} context={context} detail={error}", error.pc, error.opcode.map_or_else(|| "none".to_owned(), |opcode| format!("0x{opcode:02X}"))).unwrap();
                }
            }
        }
    }

    let opcode_counts = counts
        .opcodes
        .iter()
        .map(|(opcode, count)| format!("{opcode:02X}:{count}"))
        .collect::<Vec<_>>()
        .join(",");
    let total = format!("TOTAL {counts} opcode_counts={opcode_counts}\n");
    log.push_str(&total);
    print!("{log}");
    assert!(counts.scripts > 0, "no .ws2 entries found");
    assert!(
        counts.completed > 0,
        "no scripts completed under the candidate profile"
    );
    assert_eq!(
        counts.truncated, 0,
        "truncated script layouts indicate a possible layout error; see log"
    );
    assert_eq!(
        counts.unterminated, 0,
        "unterminated strings indicate a possible layout error; see log"
    );
    let _ = io::stdout().flush();
}

#[test]
#[ignore = "requires game archives in ADVHD_SAMPLE_DIR with native layouts and aligned direct targets"]
fn audit_real_ws2_direct_transfers() {
    use advhd_script::{audit_native_direct_transfers, TargetLocation};
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let mut scripts = 0;
    let mut transfers = 0;
    for path in archive_paths(&directory).unwrap() {
        let bytes = read_archive(&path).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        for (index, entry) in archive.entries().iter().enumerate() {
            if !is_ws2(entry.name()) {
                continue;
            }
            let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
            let body: Vec<u8> = envelope
                .encoded_body
                .iter()
                .map(|b| b.rotate_right(2))
                .collect();
            let audit = audit_native_direct_transfers(&body, 1_000_000)
                .unwrap_or_else(|error| panic!("{path:?} entry={index}: {error}"));
            for transfer in &audit.transfers {
                assert_eq!(
                    transfer.location,
                    TargetLocation::InstructionStart,
                    "{path:?} entry={index} {transfer:?}"
                );
            }
            scripts += 1;
            transfers += audit.transfers.len();
        }
    }
    assert!(scripts > 0);
    assert!(transfers > 0);
    println!("FLOW scripts={scripts} transfers={transfers} all_targets_at_instruction_starts=true");
}

#[test]
#[ignore = "requires native-profile archives; isolated steps with injected flag state, not gameplay"]
fn step_real_ws2_control_subset() {
    use advhd_vm::{NativeControlVm, NativeProgram, VmError};
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let (
        mut numeric_conditions,
        mut numeric_writes,
        mut unsupported_arithmetic,
        mut zero_divisions,
    ) = (0, 0, 0, 0);
    let (mut scripts, mut writes, mut jumps, mut conditions, mut unsupported_conditions) =
        (0, 0, 0, 0, 0);
    for path in archive_paths(&directory).unwrap() {
        let bytes = read_archive(&path).unwrap();
        let archive = WillV2Archive::parse(&bytes).unwrap();
        for entry in archive.entries() {
            if !is_ws2(entry.name()) {
                continue;
            }
            let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
            let body: Vec<u8> = envelope
                .encoded_body
                .iter()
                .map(|b| b.rotate_right(2))
                .collect();
            let program = NativeProgram::decode(&body, 1_000_000).unwrap();
            let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
            scripts += 1;
            while let Some(i) = decoder.next_instruction().unwrap() {
                match i.opcode {
                    0x02 | 0x06 => {
                        let mut vm = NativeControlVm::new(&program, vec![], i.pc).unwrap();
                        vm.step().unwrap();
                        assert_eq!(
                            vm.pc(),
                            u32::from_le_bytes(i.operands[..4].try_into().unwrap()) as usize
                        );
                        jumps += 1;
                    }
                    0x09 => {
                        let config = i.operands[0];
                        let index = i16::from_le_bytes(i.operands[1..3].try_into().unwrap());
                        if config & 0x7f > 4 {
                            let mut vm = NativeControlVm::new(&program, vec![], i.pc).unwrap();
                            assert_eq!(
                                vm.step(),
                                Err(VmError::UnsupportedArithmetic { pc: i.pc, config })
                            );
                            unsupported_arithmetic += 1;
                            continue;
                        }
                        assert!(index >= 0);
                        let raw_rhs = f32::from_le_bytes(i.operands[3..7].try_into().unwrap());
                        let mut count = index as usize + 2;
                        let rhs = if config & 0x80 != 0 {
                            assert!(
                                raw_rhs.is_finite()
                                    && (0.0..1_000_000.0).contains(&raw_rhs.trunc()),
                                "sample indirect index outside fixture budget"
                            );
                            count = count.max(raw_rhs as usize + 2);
                            2.0
                        } else {
                            raw_rhs
                        };
                        let mut vm =
                            NativeControlVm::with_numbers(&program, vec![], vec![2.0; count], i.pc)
                                .unwrap();
                        if config & 0x7f == 4 && rhs == 0.0 {
                            assert_eq!(vm.step(), Err(VmError::DivisionByZero { pc: i.pc }));
                            assert_eq!(vm.pc(), i.pc);
                            assert_eq!(vm.numbers()[index as usize], 2.0);
                            zero_divisions += 1;
                        } else {
                            let expected = match config & 0x7f {
                                0 => rhs,
                                1 => rhs + 2.0,
                                2 => 2.0 - rhs,
                                3 => rhs * 2.0,
                                4 => 2.0 / rhs,
                                _ => unreachable!(),
                            };
                            vm.step().unwrap();
                            let got = vm.numbers()[index as usize];
                            assert!(got == expected || got.is_nan() && expected.is_nan());
                            assert_eq!(vm.pc(), i.next_pc);
                            numeric_writes += 1;
                        }
                        assert_eq!(vm.numbers()[index as usize + 1], 2.0);
                    }
                    0x0B => {
                        let index = i16::from_le_bytes(i.operands[..2].try_into().unwrap());
                        assert!(index >= 0);
                        let mut vm =
                            NativeControlVm::new(&program, vec![true; index as usize + 2], i.pc)
                                .unwrap();
                        vm.step().unwrap();
                        assert_eq!(vm.flags()[index as usize], i.operands[2] != 0);
                        assert!(vm.flags()[index as usize + 1]);
                        assert_eq!(vm.pc(), i.next_pc);
                        writes += 1;
                    }
                    0x01 => {
                        let config = i.operands[0];
                        if config > 5 && !(0x80..=0x85).contains(&config) {
                            let mut vm = NativeControlVm::new(&program, vec![], i.pc).unwrap();
                            assert_eq!(
                                vm.step().unwrap_err(),
                                VmError::UnsupportedCondition { pc: i.pc, config }
                            );
                            assert_eq!(vm.pc(), i.pc);
                            unsupported_conditions += 1;
                            continue;
                        }
                        let index = i16::from_le_bytes(i.operands[1..3].try_into().unwrap());
                        assert!(index >= 0);
                        if config & 0x80 != 0 {
                            let rhs = f32::from_le_bytes(i.operands[3..7].try_into().unwrap());
                            let primary = u32::from_le_bytes(i.operands[7..11].try_into().unwrap());
                            let fallback =
                                u32::from_le_bytes(i.operands[11..15].try_into().unwrap());
                            for left in [-1.0, 0.0, 1.0, f32::NAN] {
                                let expected = match config & 0x3f {
                                    0 => left >= rhs,
                                    1 => left <= rhs,
                                    2 => left == rhs,
                                    3 => left != rhs,
                                    4 => left > rhs,
                                    5 => left < rhs,
                                    _ => unreachable!(),
                                };
                                let mut vm = NativeControlVm::with_numbers(
                                    &program,
                                    vec![],
                                    vec![left; index as usize + 1],
                                    i.pc,
                                )
                                .unwrap();
                                vm.step().unwrap();
                                assert_eq!(
                                    vm.pc(),
                                    if expected {
                                        i.next_pc
                                    } else {
                                        (if primary != 0 { primary } else { fallback }) as usize
                                    }
                                );
                                numeric_conditions += 1;
                            }
                            continue;
                        }
                        let rhs = f32::from_le_bytes(i.operands[3..7].try_into().unwrap()) != 0.0;
                        let primary = u32::from_le_bytes(i.operands[7..11].try_into().unwrap());
                        let fallback = u32::from_le_bytes(i.operands[11..15].try_into().unwrap());
                        for left in [false, true] {
                            let expected = match config {
                                0 => left >= rhs,
                                1 => left <= rhs,
                                2 => left == rhs,
                                3 => left != rhs,
                                4 => left & !rhs,
                                5 => !left & rhs,
                                _ => unreachable!(),
                            };
                            let mut vm = NativeControlVm::new(
                                &program,
                                vec![left; index as usize + 1],
                                i.pc,
                            )
                            .unwrap();
                            vm.step().unwrap();
                            assert_eq!(
                                vm.pc(),
                                if expected {
                                    i.next_pc
                                } else {
                                    (if primary != 0 { primary } else { fallback }) as usize
                                }
                            );
                            conditions += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(scripts > 0 && writes > 0 && jumps > 0 && conditions > 0);
    println!("NUMERIC condition_steps={numeric_conditions} writes={numeric_writes} unsupported_arithmetic={unsupported_arithmetic} zero_divisions={zero_divisions}");
    println!("CONTROL scripts={scripts} flag_writes={writes} direct_jumps={jumps} flag_condition_steps={conditions} unsupported_condition_records={unsupported_conditions}");
}

#[test]
#[ignore = "requires explicit opening archive and Lua-resolved graphics archive; does not execute opcode 33"]
fn decode_real_opening_graphics_resource() {
    use advhd_script::native_graphics::GraphicsLoadParameters;
    let script_path =
        PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").expect("set ADVHD_ARCHIVE_PATH"));
    let graphic_path = PathBuf::from(
        env::var_os("ADVHD_GRAPHICS_ARCHIVE_PATH")
            .expect("set ADVHD_GRAPHICS_ARCHIVE_PATH from the game's Lua mapping"),
    );
    let name = env::var("ADVHD_REFERENCE_ENTRY").expect("set ADVHD_REFERENCE_ENTRY");
    let script_bytes = read_archive(&script_path).unwrap();
    let archive = WillV2Archive::parse(&script_bytes).unwrap();
    let matching: Vec<_> = archive
        .entries()
        .iter()
        .filter(|e| e.name().eq_ignore_ascii_case(&name))
        .collect();
    assert_eq!(matching.len(), 1);
    let envelope = Footer8Envelope::split_raw(matching[0].raw_payload()).unwrap();
    let body: Vec<_> = envelope
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let instruction = loop {
        let i = decoder
            .next_instruction()
            .unwrap()
            .expect("opening graphics instruction");
        if i.opcode == 0x33 {
            break i;
        }
    };
    assert_eq!(instruction.pc, 8);
    let parameters = GraphicsLoadParameters::parse(instruction.operands).unwrap();
    // This sample's resource identifier is ASCII. This is not a production
    // text decoder for other profiles or non-ASCII resource identifiers.
    assert!(parameters.resource_name.is_ascii());
    let resource_name = std::str::from_utf8(parameters.resource_name).unwrap();
    let graphics_bytes = read_archive(&graphic_path).unwrap();
    let graphics = WillV2Archive::parse(&graphics_bytes).unwrap();
    let matching: Vec<_> = graphics
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| e.name().eq_ignore_ascii_case(resource_name))
        .collect();
    assert_eq!(matching.len(), 1);
    let (index, entry) = matching[0];
    let image = advhd_image::decode_png_rgba8(entry.raw_payload(), Default::default()).unwrap();
    assert_eq!((image.width(), image.height()), (1280, 720));
    println!("OPENING_GRAPHIC pc={} entry={} flags=({}, {}) width={} height={} rgba_bytes={} lua_mapping=external source=original rendered=false opcode_executed=false",instruction.pc,index,parameters.option_flag,parameters.option_value,image.width(),image.height(),image.rgba().len());
}

#[test]
#[ignore = "requires explicit script, Lua-resolved graphics, and call archives; CPU-only graphics host"]
fn execute_real_opening_standard_layer() {
    opening_state_trace(false, false, false, false, false, false, 0);
}

#[test]
#[ignore = "real scripts and pixels, explicit prepared-state host fixture; no renderer or native prefetch"]
fn execute_real_opening_through_transition_and_timer() {
    opening_state_trace(true, false, false, false, false, false, 0);
}

#[test]
#[ignore = "requires Lua-resolved next graphics archive; prepared-state fixture without rendering"]
fn execute_real_opening_next_layer() {
    opening_state_trace(true, true, false, false, false, false, 0);
}

#[test]
#[ignore = "requires original Bgm archive; PCM state fixture, no audio device"]
fn execute_real_opening_first_bgm() {
    opening_state_trace(true, true, true, false, false, false, 0);
}

#[test]
#[ignore = "requires original Se archive; nonvoice no-duck context and PCM state fixture"]
fn execute_real_opening_first_sound() {
    opening_state_trace(true, true, true, true, false, false, 0);
}

#[test]
#[ignore = "requires original scripts, graphics and audio archives"]
fn execute_real_opening_first_pna_layer() {
    opening_state_trace(true, true, true, true, true, false, 0);
}

#[test]
#[ignore = "requires original scripts, graphics and audio archives"]
fn execute_real_opening_pna_playback_and_wait() {
    opening_state_trace(true, true, true, true, true, true, 0);
}

#[test]
#[ignore = "requires original archives; CPU scene state, not rendered frames"]
fn real_opening_two_layers_ordered() {
    opening_state_trace(true, true, true, true, true, true, 791);
}

#[test]
#[ignore = "requires original archives; CPU scene and audio decoding only"]
fn real_opening_layer_quake_and_timer() {
    opening_state_trace(true, true, true, true, true, true, 1187);
}

#[test]
#[ignore = "requires original archives; explicit offline fade-state fixture"]
fn real_opening_audio_stop_detaches_and_retains_fade() {
    opening_state_trace(true, true, true, true, true, true, 1207);
}

#[test]
#[ignore = "requires original graphics and audio archives; CPU state only"]
fn real_opening_before_scene_shake() {
    opening_state_trace(true, true, true, true, true, true, 1770);
}

#[test]
#[ignore = "requires original archives; state trace through scene shake before text setup"]
fn real_opening_through_scene_shake() {
    opening_state_trace(true, true, true, true, true, true, 2217);
}

#[test]
#[ignore = "requires original archives; explicit CPU name-component and callback fixture"]
fn real_opening_clears_speaker_before_first_text() {
    opening_state_trace(true, true, true, true, true, true, 2220);
}

#[test]
#[ignore = "requires original archives; CPU text/config and injected window/capture events, no rendering"]
fn real_opening_reaches_first_text_wait() {
    opening_state_trace(true, true, true, true, true, true, 2278);
}

#[test]
#[ignore = "requires original archives; explicit full-page Advance input and CPU callbacks"]
fn real_opening_click_continues_to_second_text_wait() {
    opening_state_trace(true, true, true, true, true, true, 2323);
}

fn opening_state_trace(
    include_transition: bool,
    include_next_layer: bool,
    include_bgm: bool,
    include_sound: bool,
    include_pna: bool,
    include_pna_play: bool,
    extended_stop: usize,
) {
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope {
            session_resource_cache: true,
            resource_cache_diagnostics: false,
            include_transition,
            include_next_layer,
            include_bgm,
            include_sound,
            include_pna,
            include_pna_play,
            extended_stop,
            retain_history_checkpoints: true,
            delegate_audio_playback: false,
            follow_script_transfers: false,
            transferred_text_limit: None,
            timer_input_enabled: true,
            pna_input_enabled: true,
            window_effects_enabled: false,
            parallel_callbacks_enabled: true,
            phase_checkpoint_enabled: false,
            scene_phase_checkpoint_enabled: false,
            mixed_scene_phase_checkpoint_enabled: false,
            staged_scene_capture_enabled: false,
            parallel_skip_enabled: false,
        },
        |_, _, can_continue| can_continue
    ));
}

#[test]
#[ignore = "requires explicit original script archive; timer segment only, not a whole opening run"]
fn execute_real_opening_timer_pair() {
    use advhd_vm::*;
    let path = PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").unwrap());
    let reference = env::var("ADVHD_REFERENCE_ENTRY").unwrap();
    let bytes = read_archive(&path).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entries: Vec<_> = archive
        .entries()
        .iter()
        .filter(|e| e.name().eq_ignore_ascii_case(&reference))
        .collect();
    assert_eq!(entries.len(), 1);
    let body: Vec<_> = Footer8Envelope::split_raw(entries[0].raw_payload())
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let program = NativeProgram::decode(&body, 1_000_000).unwrap();
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let start = loop {
        let instruction = decoder.next_instruction().unwrap().unwrap();
        if instruction.opcode == 0x11 {
            break instruction.pc;
        }
    };
    let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], start).unwrap(), 8);
    let resolve = |name: &[u8]| -> Result<Vec<u16>, &'static str> {
        if !name.is_ascii() {
            return Err("sample timer name is not ASCII");
        }
        Ok(name.iter().map(|&b| u16::from(b)).collect())
    };
    let settings = TimerSettings {
        speed: 0,
        fast: false,
    }; // explicit test configuration
    vm.step_timer(resolve, settings).unwrap();
    assert_eq!(vm.location().opcode, Some(0x12));
    let duration = vm.timers().iter().next().unwrap().1.duration_ticks;
    assert_eq!(duration, 500);
    vm.step_timer(resolve, settings).unwrap();
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.advance_timers(duration - 1), 0);
    assert_eq!(vm.consume_timer_events(), 0);
    assert_eq!(vm.advance_timers(1), 1);
    assert_eq!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::WaitingForTimer
    );
    assert_eq!(vm.consume_timer_events(), 1);
    assert_eq!(vm.location().opcode, Some(0x64));
    assert_eq!(vm.location().pc, 106);
    assert!(matches!(
        vm.step(|_| None).unwrap(),
        ScriptStepOutcome::SceneCaptureRequested(_)
    ));
    println!("OPENING_TIMER_SEGMENT from_pc={start} resumed_pc=106 elapsed_ticks={duration} completion=queued_and_consumed next_wait=scene_capture entry_prefix_executed=false rendered=false text_wait_reached=false");
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn delegated_device_audio_preserves_original_playback_commands_and_pages() {
    fn run(delegated: bool) -> (Vec<advhd_probe::AudioEvent>, Vec<(usize, Vec<u16>)>) {
        let mut audio = Vec::new();
        let mut pages = Vec::new();
        assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
            &advhd_probe::OpeningFiles::from_env(),
            advhd_probe::ProbeScope {
                retain_history_checkpoints: false,
                delegate_audio_playback: delegated,
                ..advhd_probe::ProbeScope::first_twenty_one_pages()
            },
            |text, wait, can_continue, _| {
                pages.push((wait.next_pc, text.markup.text.clone()));
                can_continue
            },
            |event| audio.push(event),
            |_| true,
        ));
        (audio, pages)
    }
    let cpu = run(false);
    let device = run(true);
    assert_eq!(cpu, device);
    assert_eq!(device.1.len(), 21);
    assert!(device.0.iter().any(
        |event| matches!(event, advhd_probe::AudioEvent::Play(track) if track.archive == "Bgm.arc")
    ));
    assert!(device.0.iter().any(
        |event| matches!(event, advhd_probe::AudioEvent::Play(track) if track.archive == "Se.arc")
    ));
    assert!(device.0.iter().any(|event| matches!(event, advhd_probe::AudioEvent::Play(track) if track.archive == "Voice.arc")));
}

#[test]
#[ignore = "requires legally supplied original game archives including Chip1.arc"]
fn real_opening_third_page_with_scene() {
    let mut pages = Vec::new();
    let mut frames = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_three_pages(),
        |text, wait, can_continue, frame| {
            assert_eq!((frame.width, frame.height), (1280, 720));
            assert!(frame.argb.iter().any(|p| *p as u32 != 0xff000000));
            frames.push(frame.argb.iter().fold(0xcbf29ce484222325u64, |h, p| {
                (h ^ u64::from(*p as u32)).wrapping_mul(0x100000001b3)
            }));
            pages.push((text.line_id, wait.next_pc));
            can_continue
        }
    ));
    assert_eq!(pages, [(0, 2278), (1, 2323), (2, 3301)]);
    assert_eq!(frames[0], frames[1]);
    assert_ne!(frames[1], frames[2]);
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn real_opening_thirteen_pages_with_scene() {
    let mut pages = Vec::new();
    let mut frames = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_thirteen_pages(),
        |text, wait, can_continue, frame| {
            assert_eq!((frame.width, frame.height), (1280, 720));
            assert!(frame.argb.iter().any(|p| *p as u32 != 0xff000000));
            frames.push(frame.argb.iter().fold(0xcbf29ce484222325u64, |h, p| {
                (h ^ u64::from(*p as u32)).wrapping_mul(0x100000001b3)
            }));
            pages.push((text.line_id, wait.next_pc));
            can_continue
        }
    ));
    assert_eq!(
        pages,
        [
            (0, 2278),
            (1, 2323),
            (2, 3301),
            (3, 3884),
            (4, 3951),
            (5, 4569),
            (6, 4644),
            (7, 5080),
            (8, 5169),
            (9, 7281),
            (10, 7326),
            (11, 7389),
            (12, 7478)
        ]
    );
    assert_ne!(
        frames[8], frames[9],
        "new background and character scene must replace the CG"
    );
    assert!(
        frames[9..].windows(2).all(|pair| pair[0] == pair[1]),
        "this still-frame probe does not advance the 30-second animations during text input"
    );
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn real_opening_nine_pages_with_scene() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_nine_pages(),
        |text, wait, can_continue, frame| {
            assert!(frame.argb.iter().any(|p| *p as u32 != 0xff000000));
            pages.push((text.line_id, wait.next_pc));
            can_continue
        }
    ));
    assert_eq!(
        pages,
        [
            (0, 2278),
            (1, 2323),
            (2, 3301),
            (3, 3884),
            (4, 3951),
            (5, 4569),
            (6, 4644),
            (7, 5080),
            (8, 5169)
        ]
    );
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn real_opening_fifteen_pages_with_scene() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_fifteen_pages(),
        |text, wait, can_continue, frame| {
            assert!(frame.argb.iter().any(|p| *p as u32 != 0xff000000));
            pages.push((text.line_id, wait.next_pc));
            can_continue
        },
    ));
    assert_eq!(pages.len(), 15);
    assert_eq!(pages[12..], [(12, 7478), (13, 7864), (14, 7931)]);
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn real_opening_sixteen_pages_with_scene() {
    let mut pages = Vec::new();
    let mut last_frame = None;
    assert!(advhd_probe::run_opening_scene_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_sixteen_pages(),
        |text, wait, can_continue, frame| {
            if wait.next_pc == 8334 {
                assert_ne!(last_frame.as_ref(), Some(&frame.argb));
                assert!(frame.argb.iter().any(|p| *p as u32 != 0xff000000));
            }
            last_frame = Some(frame.argb);
            pages.push((text.line_id, wait.next_pc));
            can_continue
        },
    ));
    assert_eq!(pages.len(), 16);
    assert_eq!(pages[14..], [(14, 7931), (15, 8334)]);
}

#[test]
#[ignore = "requires legally supplied original game archives"]
fn real_opening_normal_mode_fades_bgm_after_page_sixteen() {
    use advhd_probe::AudioEvent;
    let mut events = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_opening_bgm_stop(),
        |_, _, can_continue, _| can_continue,
        |event| match &event {
            AudioEvent::Play(track) if track.slot == "bgm01" => events.push(event),
            AudioEvent::Stop { slot, .. } if slot == "bgm01" => events.push(event),
            _ => {}
        },
    ));
    assert!(matches!(
        events.as_slice(),
        [
            AudioEvent::Play(_),
            AudioEvent::Stop {
                fade_ticks: 500,
                ..
            }
        ]
    ));
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_seventeen_pages_with_voice_and_name() {
    let mut pages = Vec::new();
    let mut speakers = Vec::new();
    let mut voices = 0;
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_seventeen_pages(),
        |text, wait, can_continue, _| {
            pages.push((text.line_id, wait.next_pc));
            can_continue
        },
        |event| match event {
            advhd_probe::AudioEvent::Speaker { name } if !name.is_empty() => speakers.push(name),
            advhd_probe::AudioEvent::Play(track) if track.archive == "Voice.arc" => voices += 1,
            _ => {}
        },
    ));
    assert_eq!(pages.len(), 17);
    assert_eq!(pages.last(), Some(&(16, 9435)));
    assert_eq!(voices, 1);
    assert_eq!(speakers.len(), 1);
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_twenty_one_pages_with_rain() {
    let mut pages = Vec::new();
    let mut loops = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::first_twenty_one_pages(),
        |text, wait, can_continue, _| {
            pages.push((text.line_id, wait.next_pc));
            can_continue
        },
        |event| {
            if let advhd_probe::AudioEvent::Play(track) = event {
                if track.archive == "Se.arc" && track.repeats == -1 {
                    loops.push(track);
                }
            }
        },
    ));
    assert_eq!(loops.len(), 1);
    assert_eq!(
        (
            loops[0].base_volume,
            loops[0].fade_in_ticks,
            loops[0].delay_ticks
        ),
        (500, 1500, 0)
    );
    assert_eq!(pages.len(), 21);
    assert_eq!(pages.last(), Some(&(20, 10269)));
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_rain_sound_fade_and_effect_removal() {
    let mut stops = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_rain_removal(),
        |_, _, can_continue, _| can_continue,
        |event| {
            if let advhd_probe::AudioEvent::Stop { slot, fade_ticks } = event {
                if slot == "se01" {
                    stops.push(fade_ticks);
                }
            }
        },
    ));
    assert!(stops.contains(&1000));
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_title_prefix_preserves_blur_queue_and_delayed_sound() {
    let mut delayed = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::before_parallel_title(),
        |_, _, can_continue, _| can_continue,
        |event| {
            if let advhd_probe::AudioEvent::Play(track) = event {
                if track.delay_ticks != 0 {
                    delayed.push(track);
                }
            }
        },
    ));
    assert_eq!(delayed.len(), 1);
    assert_eq!(
        (
            delayed[0].archive,
            delayed[0].base_volume,
            delayed[0].delay_ticks,
            delayed[0].repeats == -1
        ),
        ("Se.arc", 800, 500, false)
    );
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_first_parallel_title_releases_child() {
    use advhd_probe::SceneUpdate;
    let mut title_frames = Vec::new();
    let mut ticks = 0;
    assert!(advhd_probe::run_opening_scene_probe_with_updates(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::after_first_parallel_title(),
        |_, _, can_continue, _| can_continue,
        |_| {},
        |event| {
            match event {
                SceneUpdate::Picture { pc, render, .. }
                    if matches!(pc, 10962 | 11070 | 11176 | 11599) =>
                {
                    let frame = render();
                    assert_eq!((frame.width, frame.height), (1280, 720));
                    assert!(frame
                        .argb
                        .iter()
                        .any(|&pixel| pixel != 0xff000000_u32 as i32));
                    title_frames.push(pc);
                }
                SceneUpdate::Tick(delta) | SceneUpdate::EffectTick(delta) => ticks += delta,
                _ => {}
            }
            true
        },
    ));
    assert_eq!(title_frames, [10962, 11070, 11176, 11599]);
    assert!(ticks >= 2800);
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_resumes_dialogue_after_parallel_title() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::after_parallel_title(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(&pages[21..], &[13207, 13298, 13351]);
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_continues_through_item_reveal() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_item_reveal(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(
        &pages[24..],
        &[13803, 13856, 13945, 13982, 14063, 14317, 14382, 14485, 14562, 14605]
    );
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_archives_item_caption_without_input_wait() {
    let mut pages = Vec::new();
    let mut archived = 0;
    assert!(advhd_probe::run_opening_scene_probe_with_audio(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::after_item_reveal(),
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |event| {
            if matches!(event, advhd_probe::AudioEvent::ArchivedText { .. }) {
                archived += 1;
            }
        },
    ));
    assert_eq!(&pages[34..], &[14990, 15085]);
    assert_eq!(archived, 1);
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_continues_past_item_bloom() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::after_item_bloom(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(&pages[36..], &[15467, 15516]);
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_continues_through_courtyard() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_courtyard(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(pages.len(), 54);
    assert_eq!(pages.last(), Some(&17619));
}

#[test]
#[ignore = "requires legally supplied original game archives including Voice.arc"]
fn real_opening_renders_character_parts_after_courtyard() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_character_scene(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(&pages[54..], &[18676, 18729, 18912, 18965]);
}

#[test]
#[ignore = "requires legally supplied original archives including Chip5.arc and Voice.arc"]
fn real_opening_continues_through_face_scene() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_face_scene(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(
        &pages[58..],
        &[19090, 19586, 19687, 19790, 19861, 19946, 20202, 20284, 20377, 20494]
    );
}

#[test]
#[ignore = "requires legally supplied original archives including Chip5.arc and Voice.arc"]
fn real_opening_continues_through_tilted_character() {
    let mut pages = Vec::new();
    let mut previous_motion = None;
    let mut changed_motion = false;
    assert!(advhd_probe::run_opening_scene_probe_with_updates(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_tilted_character(),
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |_| {},
        |update| {
            if let advhd_probe::SceneUpdate::Motion { pc: 22501, render } = update {
                let frame = render().argb;
                changed_motion |= previous_motion
                    .as_ref()
                    .is_some_and(|previous| previous != &frame);
                previous_motion = Some(frame);
            }
            true
        },
    ));
    assert_eq!(pages.len(), 81);
    assert_eq!(pages.last(), Some(&23146));
    assert!(
        changed_motion,
        "the original blocking animation did not move"
    );
}

#[test]
#[ignore = "requires legally supplied Se.arc"]
fn real_opening_resolves_original_system_cues() {
    let files = advhd_probe::OpeningFiles::from_env();
    let archive = files.se.as_ref().unwrap();
    let root = archive.parent().unwrap();
    let data = std::fs::read(archive).unwrap();
    let arc = advhd_archive::WillV2Archive::parse(&data).unwrap();
    for (cue, file) in [
        ("cursor", "SYS01.ogg"),
        ("cancel", "SYS02.ogg"),
        ("qsave", "SYS03.ogg"),
        ("qload", "SYS03.ogg"),
    ] {
        let expected = arc
            .entries()
            .iter()
            .find(|entry| entry.name().eq_ignore_ascii_case(file))
            .unwrap();
        let track = advhd_probe::opening_system_sound(root, cue).unwrap();
        assert_eq!(
            (track.offset, track.length),
            (
                expected.payload_offset() as u64,
                expected.raw_payload().len() as u64
            )
        );
        assert_eq!(track.slot, "systemse");
        assert_eq!(track.repeats, 0);
        assert!(expected.raw_payload().starts_with(b"OggS"));
        if cue == "cursor" {
            let pcm =
                advhd_audio::PcmClip::decode_vorbis(expected.raw_payload(), 44100 * 10).unwrap();
            assert_eq!(track.source_channels, pcm.channels());
            assert_eq!(track.source_channels, 1);
        }
    }
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_white_flash() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_white_flash(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(&pages[80..], &[23146, 23648, 23883]);
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_memory_scene() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_memory_scene(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(
        &pages[82..],
        &[23883, 24302, 24923, 25014, 25095, 25130, 25945, 26200]
    );
}

#[test]
#[ignore = "requires legally supplied SysGraphic.arc"]
fn real_opening_loads_original_system_artwork() {
    let files = advhd_probe::OpeningFiles::from_env();
    let root = files.opening.parent().unwrap();
    let frame = advhd_probe::opening_message_background(root).unwrap();
    assert_eq!((frame.width, frame.height), (1280, 720));
    assert!(frame.argb[..1280 * 524].iter().all(|&pixel| pixel == 0));
    assert!(frame.argb[1280 * 524..].iter().any(|&pixel| pixel != 0));
    let title = advhd_probe::opening_title_background(root).unwrap();
    assert_eq!((title.width, title.height), (1280, 720));
    assert!(title.argb.iter().all(|&pixel| (pixel as u32 >> 24) == 255));
    assert!(title.argb.iter().any(|&pixel| pixel as u32 != 0xff000000));
    let buttons = advhd_probe::opening_menu(root, true).unwrap();
    assert_eq!(
        buttons
            .iter()
            .map(|b| (b.action, b.bounds))
            .collect::<Vec<_>>(),
        [
            (100, [196, 651, 136, 67]),
            (110, [333, 651, 200, 67]),
            (101, [534, 651, 130, 67]),
            (102, [665, 651, 158, 67]),
            (103, [824, 651, 144, 67]),
            (104, [969, 651, 116, 67]),
        ],
    );
    let buttons = advhd_probe::opening_menu(root, false).unwrap();
    assert_eq!(
        buttons
            .iter()
            .map(|b| (b.action, b.bounds))
            .collect::<Vec<_>>(),
        [
            (7, [331, 692, 99, 28]),
            (8, [432, 692, 104, 28]),
            (9, [538, 692, 81, 28]),
            (10, [621, 692, 86, 28]),
            (4, [709, 692, 30, 28]),
            (3, [745, 692, 30, 28]),
            (2, [781, 692, 30, 28]),
            (11, [817, 692, 30, 28]),
            (5, [853, 692, 30, 28]),
            (1, [889, 692, 30, 28]),
            (6, [925, 692, 30, 28]),
        ],
    );
}

#[test]
#[ignore = "requires legally supplied AdvHD.cmv"]
fn real_settings_menu_child_geometry_and_visibility() {
    use advhd_probe::{menu_layers::MenuLayer, Frame};

    let files = advhd_probe::OpeningFiles::from_env();
    let root = files.opening.parent().unwrap();
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna").unwrap();
    assert_eq!(base.canvas(), (1280, 720));
    assert!(base.part(78).is_err());
    base.initialize(78, false).unwrap();
    assert_eq!(base.part(78).unwrap().rect, [837, 629, 94, 64]);
    base.initialize(78, true).unwrap();
    assert!(!base.part(78).unwrap().visible);
    let mut frame = Frame::black(1280, 720);
    base.draw(&mut frame);
    assert!(frame
        .argb
        .iter()
        .all(|&pixel| pixel == 0xff000000u32 as i32));

    for index in [83, 84, 85, 86] {
        base.initialize(index, true).unwrap();
    }
    assert_eq!(base.part(85).unwrap().rect, [5, 5, 1270, 710]);
    assert_eq!(base.part(85).unwrap().color, [1.0, 1.0, 1.0, 43.0 / 255.0]);
    base.draw(&mut frame);
    assert!(frame
        .argb
        .iter()
        .any(|&pixel| pixel != 0xff000000u32 as i32));

    let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P1.pna").unwrap();
    page.initialize(51, true).unwrap();
    assert_eq!(page.part(51).unwrap().rect, [107, 153, 160, 90]);
    assert!(page.reference(48, true).is_err());
    page.initialize(48, false).unwrap();
    let source = page.part(48).unwrap();
    let mut preview = page.reference(48, true).unwrap();
    assert_eq!(preview.rect, [0, 0, source.rect[2], source.rect[3]]);
    assert!(preview.visible);
    preview.color[3] = 0.25;
    assert!(!source.visible);
    assert_eq!(source.color[3], 1.0);
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_courtyard_exchange() {
    let mut pages = Vec::new();
    assert!(advhd_probe::run_opening_probe(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_courtyard_exchange(),
        |_, wait, can_continue| {
            pages.push(wait.next_pc);
            can_continue
        },
    ));
    assert_eq!(
        &pages[90..],
        &[0x66c9, 0x679e, 0x67f3, 0x68e0, 0x6945, 0x6ae6, 0x6b33, 0x6c16, 0x6d11, 0x6d78]
    );
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_next_courtyard_scene() {
    let mut pages = Vec::new();
    let mut first_frame = None;
    let mut moved = false;
    assert!(advhd_probe::run_opening_scene_probe_with_updates(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_next_courtyard_scene(),
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |_| {},
        |update| {
            if moved {
                return true;
            }
            if let advhd_probe::SceneUpdate::Motion { pc: 0x73b6, render } = update {
                let pixels = render().argb;
                if let Some(first) = &first_frame {
                    moved = first != &pixels;
                } else {
                    first_frame = Some(pixels);
                }
            }
            true
        },
    ));
    assert_eq!(
        &pages[100..],
        &[0x706e, 0x70bb, 0x7209, 0x745e, 0x74cb, 0x7544, 0x75b5, 0x7652]
    );
    assert!(moved, "background movement during the original timer wait");
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_scene_blur_sequence() {
    let mut pages = Vec::new();
    let mut final_pixels = None;
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_scene_blur_sequence(),
        |_, wait, can_continue, render| {
            pages.push(wait.next_pc);
            if !can_continue {
                final_pixels = Some(render().argb);
            }
            can_continue
        },
        |_| {},
        |_| true,
    ));
    assert_eq!(pages.len(), 148);
    assert_eq!(
        &pages[141..],
        &[0x8c09, 0x8c72, 0x8e26, 0x8f9b, 0x8fb8, 0x8fff, 0x91e3]
    );
    assert!(final_pixels
        .unwrap()
        .iter()
        .any(|&pixel| pixel != 0xff00_0000u32 as i32));
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_masked_scene_sequence() {
    let mut pages = Vec::new();
    let mut masked_progress = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_masked_scene_sequence(),
        |_, wait, can_continue, render| {
            pages.push(wait.next_pc);
            if !can_continue {
                assert!(render()
                    .argb
                    .iter()
                    .any(|&pixel| pixel != 0xff00_0000u32 as i32));
            }
            can_continue
        },
        |_| {},
        |update| {
            if let advhd_probe::SceneUpdate::MaskedProgress {
                pc: 0x974b,
                progress,
                ..
            } = update
            {
                masked_progress.push(progress);
            }
            true
        },
    ));
    assert_eq!(pages.len(), 179);
    assert_eq!(pages.last(), Some(&0xb57f));
    assert!(masked_progress.len() > 2);
    assert!(masked_progress.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(masked_progress.last(), Some(&1.0));
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_camera_sequence() {
    let mut pages = Vec::new();
    let mut first_camera_frame = None;
    let mut moved = false;
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_camera_sequence(),
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |_| {},
        |update| {
            if moved {
                return true;
            }
            if let advhd_probe::SceneUpdate::Motion { pc: 0xb6e6, render } = update {
                let pixels = render().argb;
                if let Some(first) = &first_camera_frame {
                    moved = first != &pixels;
                } else {
                    first_camera_frame = Some(pixels);
                }
            }
            true
        },
    ));
    assert_eq!(pages.len(), 231);
    assert_eq!(pages.last(), Some(&0xe016));
    assert!(moved, "original camera wait must present zoom motion");
}

#[test]
#[ignore = "requires legally supplied original archives"]
fn real_opening_continues_through_scene_shake_sequence() {
    let mut pages = Vec::new();
    let mut frames = Vec::new();
    let mut pna_frames = Vec::new();
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        advhd_probe::ProbeScope::through_scene_shake_sequence(),
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |_| {},
        |update| {
            match update {
                advhd_probe::SceneUpdate::Motion { pc: 0xe668, render } => {
                    frames.push(render().argb);
                }
                advhd_probe::SceneUpdate::Motion {
                    pc: 0x137e5,
                    render,
                } => {
                    pna_frames.push(render().argb);
                }
                _ => {}
            }
            true
        },
    ));
    assert_eq!(pages.len(), 341);
    assert_eq!(pages.last(), Some(&0x13c57));
    assert!(frames.windows(2).any(|pair| pair[0] != pair[1]));
    assert!(pna_frames.windows(2).any(|pair| pair[0] != pair[1]));
}

#[test]
#[ignore = "requires the licensed sample in ADVHD_SAMPLE_DIR"]
fn real_opening_runs_through_composited_transitions_and_sd_graphics() {
    use advhd_probe::{ProbeScope, SceneUpdate};
    let mut pages = Vec::new();
    let mut effect_steps = std::collections::BTreeSet::new();
    let mut native_span = None;
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        ProbeScope {
            extended_stop: 0x269b8,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |text, wait, can_continue, _| {
            pages.push(wait.next_pc);
            if wait.from == 0x2174a {
                native_span = text.markup.x_spans.first().map(|span| span.value);
            }
            can_continue
        },
        |_| {},
        |update| {
            match update {
                SceneUpdate::Motion {
                    pc: pc @ 0x1fe89, ..
                }
                | SceneUpdate::CapturedTransitionProgress {
                    pc: pc @ (0x21540 | 0x216f4),
                    ..
                }
                | SceneUpdate::MaskedProgress {
                    pc: pc @ 0x2308c, ..
                } => {
                    effect_steps.insert(pc);
                }
                _ => {}
            }
            true
        },
    ));
    assert_eq!(pages.len(), 671);
    assert_eq!(pages.last(), Some(&0x269b8));
    assert_eq!(native_span, Some(21));
    assert_eq!(
        effect_steps.into_iter().collect::<Vec<_>>(),
        [0x1fe89, 0x21540, 0x216f4, 0x2308c]
    );
}

#[test]
#[ignore = "requires the licensed sample in ADVHD_SAMPLE_DIR"]
fn real_opening_runs_through_deferred_pna_and_async_composites() {
    use advhd_probe::{ProbeScope, SceneUpdate};
    let mut pages = Vec::new();
    let mut effects = std::collections::BTreeSet::new();
    let mut se03 = false;
    assert!(advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &advhd_probe::OpeningFiles::from_env(),
        ProbeScope {
            extended_stop: 0x312a7,
            retain_history_checkpoints: false,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, can_continue, _| {
            pages.push(wait.next_pc);
            can_continue
        },
        |audio| {
            if let advhd_probe::AudioEvent::Play(track) = audio {
                se03 |= track.slot == "se03" && track.archive == "Se.arc";
            }
        },
        |update| {
            match update {
                SceneUpdate::Motion {
                    pc: pc @ 0x2ca72, ..
                }
                | SceneUpdate::CapturedTransitionProgress {
                    pc: pc @ (0x2d536 | 0x2e012),
                    target: Some(_),
                    ..
                }
                | SceneUpdate::CapturedTransitionProgress {
                    pc: pc @ (0x30483 | 0x3059d),
                    ..
                } => {
                    effects.insert(pc);
                }
                _ => {}
            }
            true
        },
    ));
    assert_eq!(pages.len(), 830);
    assert_eq!(pages.last(), Some(&0x312a7));
    assert_eq!(
        effects.into_iter().collect::<Vec<_>>(),
        [0x2ca72, 0x2d536, 0x2e012, 0x30483, 0x3059d]
    );
    assert!(se03);
}

#[test]
#[ignore = "requires the licensed sample in ADVHD_SAMPLE_DIR"]
fn real_opening_timer_click_during_async_transition_reaches_following_text() {
    use advhd_probe::{ProbeScope, SceneUpdate};
    use std::cell::{Cell, RefCell};
    let files = advhd_probe::OpeningFiles::from_env();
    let archive_bytes = std::fs::read(&files.opening).unwrap();
    let archive = advhd_archive::WillV2Archive::parse(&archive_bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("co_01.ws2"))
        .unwrap();
    let body: Vec<_> = advhd_script::Footer8Envelope::split_raw(entry.raw_payload())
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    assert_eq!(
        &body[9905..9919],
        b"\x65\x00\x00\x00\x00\x00\x80\x3f\x00\x00\x00\x00\x00\x00"
    );
    assert_eq!(&body[10032..10046], b"\x11timer01\0\0\0\0\x80\x3f");
    assert_eq!(&body[10046..10057], b"\x12timer01\0\x01\0");
    assert_eq!(&body[10057..10060], b"\x15\0\0");
    let target = Cell::new(None);
    let elapsed = Cell::new(0u32);
    let accepted = Cell::new(false);
    let ended = Cell::new(false);
    let pages = RefCell::new(Vec::new());
    assert!(!advhd_probe::run_opening_scene_probe_with_lazy_frames(
        &files,
        ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            phase_checkpoint_enabled: true,
            scene_phase_checkpoint_enabled: true,
            mixed_scene_phase_checkpoint_enabled: true,
            staged_scene_capture_enabled: true,
            ..ProbeScope::through_composited_transitions()
        },
        |_, wait, can_continue, _| {
            if wait.next_pc > 10057 {
                assert!(accepted.get() && ended.get());
                pages.borrow_mut().push(wait.next_pc);
                if pages.borrow().len() == 2 {
                    return false;
                }
            }
            can_continue
        },
        |_| {},
        |event| {
            match event {
                SceneUpdate::AnimationWait {
                    id,
                    pc: 10057,
                    script,
                    ..
                } => {
                    assert_eq!(script, "CO_01");
                    assert_eq!(id, (1u64 << 62) | 6);
                    target.set(Some(id));
                    elapsed.set(0);
                }
                SceneUpdate::Tick(ms)
                | SceneUpdate::EffectTick(ms)
                | SceneUpdate::AnimationTick(ms)
                    if target.get().is_some() && !accepted.get() =>
                {
                    elapsed.set(elapsed.get() + ms)
                }
                SceneUpdate::PollAnimationWait { id, advance } => {
                    *advance = target.get() == Some(id) && elapsed.get() >= 208 && !accepted.get();
                    if *advance {
                        accepted.set(true);
                        println!(
                            "round114 original timer click CO_01 PC10057 id{id} after{}ms",
                            elapsed.get()
                        );
                    }
                }
                SceneUpdate::AnimationWaitEnd { id } if target.get() == Some(id) => {
                    assert!(accepted.get());
                    ended.set(true);
                }
                SceneUpdate::PollParallelText { advance, .. } => *advance = true,
                _ => {}
            }
            true
        },
    ));
    assert!(accepted.get() && ended.get());
    assert_eq!(*pages.borrow(), [10116, 10181]);
}

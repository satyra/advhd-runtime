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

fn opening_state_trace(
    include_transition: bool,
    include_next_layer: bool,
    include_bgm: bool,
    include_sound: bool,
    include_pna: bool,
    include_pna_play: bool,
    extended_stop: usize,
) {
    let include_layer_order = extended_stop != 0;
    use advhd_script::native_graphics::GraphicsLoadParameters;
    use advhd_vm::*;
    use std::rc::Rc;
    #[derive(Clone)]
    enum ImagePayload {
        Standard(Rc<advhd_image::DecodedImage>),
        Pna {
            canvas: (u32, u32),
            images: Vec<advhd_image::DecodedImage>,
            prepared: Vec<i16>,
        },
    }
    impl ImagePayload {
        fn size(&self) -> (u32, u32) {
            match self {
                Self::Standard(p) => (p.width(), p.height()),
                Self::Pna { canvas, .. } => *canvas,
            }
        }
    }
    struct Host<'a> {
        archive: WillV2Archive<'a>,
        archive_name: Vec<u16>,
        notices: Vec<bool>,
        cached_images: BTreeMap<Vec<u16>, Rc<advhd_image::DecodedImage>>,
        scene_snapshot: Vec<GraphicIdentity>,
        injected_capture: bool,
        selected_effect: Option<(u16, u8)>,
        special_resets: usize,
        next_archive: Option<PathBuf>,
        next_resource: Vec<u8>,
    }
    impl GraphicsHost for Host<'_> {
        type Payload = ImagePayload;
        type Error = String;
        fn decode_layer_name(&mut self, name: &[u8]) -> Result<Vec<u16>, String> {
            if !name.is_ascii() {
                return Err("sample host only verifies ASCII names".into());
            }
            Ok(name.iter().map(|&b| u16::from(b)).collect())
        }
        fn resolve(&mut self, p: GraphicsLoadParameters<'_>) -> Result<ResolvedGraphic, String> {
            let archive_name = if p.resource_name == self.next_resource {
                self.next_archive
                    .as_ref()
                    .ok_or("next archive is not configured")?
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else {
                self.archive_name.clone()
            };
            Ok(ResolvedGraphic {
                layer_name: self.decode_layer_name(p.layer_name)?,
                identity: GraphicIdentity {
                    archive: archive_name,
                    resource: self.decode_layer_name(p.resource_name)?,
                },
            })
        }
        fn create_standard(
            &mut self,
            id: &GraphicIdentity,
            _: bool,
            _: u8,
        ) -> Result<Self::Payload, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            if id.archive != self.archive_name {
                let path = self
                    .next_archive
                    .as_ref()
                    .ok_or("next archive is not configured")?;
                let data = streamed_resource_payload(path, &name).map_err(|e| e.to_string())?;
                let image = Rc::new(
                    advhd_image::decode_png_rgba8(&data, Default::default())
                        .map_err(|e| e.to_string())?,
                );
                self.cached_images
                    .insert(id.resource.clone(), image.clone());
                return Ok(ImagePayload::Standard(image));
            }
            let matches: Vec<_> = self
                .archive
                .entries()
                .iter()
                .filter(|e| e.name().eq_ignore_ascii_case(&name))
                .collect();
            if matches.len() != 1 {
                return Err(format!(
                    "expected unique graphics entry, got {}",
                    matches.len()
                ));
            }
            let image = Rc::new(
                advhd_image::decode_png_rgba8(matches[0].raw_payload(), Default::default())
                    .map_err(|e| e.to_string())?,
            );
            self.cached_images
                .insert(id.resource.clone(), image.clone());
            Ok(ImagePayload::Standard(image))
        }
        fn has_mos(&mut self, id: &GraphicIdentity) -> Result<bool, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            let file = name.rsplit(['\\', '/']).next().unwrap();
            let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
            let companion = format!("{stem}.mos");
            if id.archive != self.archive_name {
                let path = self
                    .next_archive
                    .as_ref()
                    .ok_or("next archive is not configured")?;
                let mut file = File::open(path).map_err(|e| e.to_string())?;
                let (prefix, length) = read_index_prefix(&mut file).map_err(|e| e.to_string())?;
                let index = advhd_archive::WillV2Index::parse(&prefix, length)
                    .map_err(|e| e.to_string())?;
                return Ok(index
                    .entries()
                    .iter()
                    .any(|entry| entry.name().eq_ignore_ascii_case(&companion)));
            }
            Ok(self
                .archive
                .entries()
                .iter()
                .any(|e| e.name().eq_ignore_ascii_case(&companion)))
        }
        fn notify_mos(&mut self, present: bool) {
            self.notices.push(present);
        }
    }
    impl PnaGraphicsHost for Host<'_> {
        fn resolve_pna(
            &mut self,
            _layer: &[u16],
            resource: &[u16],
        ) -> Result<GraphicIdentity, String> {
            // Route from the original getGraphicsArcFileName configuration;
            // this fixture is restricted to the observed opening resource.
            if resource != "ANA039A.PNA".encode_utf16().collect::<Vec<_>>() {
                return Err("unverified PNA archive route".into());
            }
            Ok(GraphicIdentity {
                archive: self.archive_name.clone(),
                resource: resource.to_vec(),
            })
        }
        fn create_pna(
            &mut self,
            id: &GraphicIdentity,
            _: bool,
            _: u8,
        ) -> Result<Self::Payload, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            let entries: Vec<_> = self
                .archive
                .entries()
                .iter()
                .filter(|e| e.name().eq_ignore_ascii_case(&name))
                .collect();
            if id.archive != self.archive_name || entries.len() != 1 {
                return Err("PNA archive identity mismatch".into());
            }
            let pna =
                advhd_image::Pna::parse(entries[0].raw_payload()).map_err(|e| e.to_string())?;
            let mut images = Vec::new();
            for record in pna.records() {
                if record.raw_record()[..4] != [0; 4] {
                    return Err("initial PNA child creation is unimplemented".into());
                }
                images.push(
                    advhd_image::decode_png_rgba8(record.payload(), Default::default())
                        .map_err(|e| e.to_string())?,
                );
            }
            Ok(ImagePayload::Pna {
                canvas: pna.canvas_size(),
                images,
                prepared: Vec::new(),
            })
        }
    }
    impl PnaAnimationHost for Host<'_> {
        fn prepare_pna_frames(
            &mut self,
            payload: &mut Self::Payload,
            frames: &[i16],
        ) -> Result<u32, String> {
            let ImagePayload::Pna {
                images, prepared, ..
            } = payload
            else {
                return Err("not a PNA payload".into());
            };
            for &index in frames {
                let index = usize::try_from(index).map_err(|_| "negative PNA frame")?;
                let image = images
                    .get(index)
                    .ok_or("PNA frame exceeds decoded resources")?;
                if image.width() == 0 || image.height() == 0 {
                    return Err("empty decoded PNA image".into());
                }
            }
            *prepared = frames.to_vec();
            // Explicit predecoded CPU resource fixture with zero preparation
            // ticks, not a renderer or measured original GPU upload duration.
            Ok(0)
        }
    }
    // This is a prepared-resource fixture for VM state tracing, not a renderer.
    // The actual prefetch loop and image capture are not simulated as supported.
    impl TransitionCompletionHost for Host<'_> {
        fn clear_transition_capture(&mut self) {
            self.injected_capture = false;
            self.selected_effect = None;
        }
        fn has_mos(&mut self) -> bool {
            self.scene_snapshot
                .clone()
                .iter()
                .any(|id| GraphicsHost::has_mos(self, id).unwrap())
        }
        fn notify_mos(&mut self, present: bool) {
            self.notices.push(present);
        }
        fn reset_special_layers(&mut self) {
            // This fixture's scene type only permits standard layers, so there
            // are no native type-12 objects to reset.
            self.special_resets += 1;
        }
    }
    impl TransitionHost for Host<'_> {
        type Error = String;
        fn prepare_transition_resources(&mut self) -> Result<(), String> {
            if !self.injected_capture || self.scene_snapshot.is_empty() {
                return Err("prepared-state fixture lacks capture or scene".into());
            }
            for id in &self.scene_snapshot {
                if !self.cached_images.contains_key(&id.resource) {
                    return Err("scene resource is not retained in decoded fixture cache".into());
                }
            }
            Ok(())
        }
        fn capture_present(&self) -> bool {
            self.injected_capture
        }
        fn effect_available(&self, index: u16) -> bool {
            // Live scene table and constructor (EDI = scene + 0x24) agree:
            // 0 -> 5160C0, 22 -> 5196F0, 38 -> 51CDB0. Controller state only, no pixels.
            matches!(index, 0 | 22 | 38)
        }
        fn select_transition(&mut self, index: u16, style: u8) -> Result<(), String> {
            if !matches!((index, style), (0 | 22 | 38, 0)) {
                return Err("unverified fixture effect/style".into());
            }
            self.selected_effect = Some((index, style));
            Ok(())
        }
        fn clear_captured_layer(&mut self) {
            self.injected_capture = false;
        }
    }
    let opening_path = PathBuf::from(env::var_os("ADVHD_ARCHIVE_PATH").unwrap());
    let graphics_path = PathBuf::from(env::var_os("ADVHD_GRAPHICS_ARCHIVE_PATH").unwrap());
    let calls_path = PathBuf::from(env::var_os("ADVHD_CALL_ARCHIVE_PATH").unwrap());
    let reference = env::var("ADVHD_REFERENCE_ENTRY").unwrap();
    let opening_bytes = read_archive(&opening_path).unwrap();
    let opening = WillV2Archive::parse(&opening_bytes).unwrap();
    let entries: Vec<_> = opening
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
    let script_identity = Path::new(entries[0].name())
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_uppercase();
    let program = NativeProgram::decode(&body, 1_000_000)
        .unwrap()
        .with_origin(script_identity.clone());
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let call_name = loop {
        let i = decoder.next_instruction().unwrap().unwrap();
        if i.opcode == 4 {
            break i.operands[..i.operands.len() - 1].to_vec();
        }
    };
    let mut scan = Decoder::new(&body, Profile::AdvHd19910Candidate);
    if include_next_layer {
        use advhd_script::native_animation::{AnimationParameters, AnimationWaitParameters};
        let mut animation_scan = Decoder::new(&body, Profile::AdvHd19910Candidate);
        let mut counts = [0; 2];
        while let Some(i) = animation_scan.next_instruction().unwrap() {
            match i.opcode {
                0x14 => break,
                0x47 => {
                    let p = AnimationParameters::parse(i.operands).unwrap();
                    assert_eq!(p.group, 1);
                    assert!(matches!(p.curve, 1 | 2));
                    assert_eq!(p.repeat, 0);
                    counts[0] += 1;
                }
                0x48 => {
                    let p = AnimationWaitParameters::parse(i.operands).unwrap();
                    assert!(matches!(p.repeat_override, 0 | 1));
                    assert!(matches!(p.wait_mode, 0 | 2));
                    assert_eq!(p.flag, 0);
                    assert!(p.callback.is_empty());
                    counts[1] += 1;
                }
                _ => {}
            }
        }
        assert_eq!(counts, [9, 4]);
        eprintln!("OPENING_ANIMATION_PARAMETERS create=9 start=4 parsed=true scope=linear_scan_not_execution");
    }
    let mut graphics_names = Vec::new();
    while let Some(i) = scan.next_instruction().unwrap() {
        if i.opcode == 0x33 {
            graphics_names.push(
                GraphicsLoadParameters::parse(i.operands)
                    .unwrap()
                    .resource_name
                    .to_vec(),
            );
            if graphics_names.len() == 2 {
                break;
            }
        }
    }
    assert!(call_name.is_ascii());
    let call_file = format!("{}.ws2", std::str::from_utf8(&call_name).unwrap());
    let calls_bytes = read_archive(&calls_path).unwrap();
    let calls = WillV2Archive::parse(&calls_bytes).unwrap();
    let entries: Vec<_> = calls
        .entries()
        .iter()
        .filter(|e| e.name().eq_ignore_ascii_case(&call_file))
        .collect();
    assert_eq!(entries.len(), 1);
    let called_body: Vec<_> = Footer8Envelope::split_raw(entries[0].raw_payload())
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let called = NativeProgram::decode(&called_body, 1_000_000).unwrap();
    let pna_call_body = if include_pna {
        let entry = calls
            .entries()
            .iter()
            .find(|e| e.name().eq_ignore_ascii_case("ANA039A.ws2"))
            .unwrap();
        Footer8Envelope::split_raw(entry.raw_payload())
            .unwrap()
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect::<Vec<_>>()
    } else {
        vec![]
    };
    let pna_call = NativeProgram::decode(&pna_call_body, 1_000_000).unwrap();

    let graphics_bytes = read_archive(&graphics_path).unwrap();
    let mut host = Host {
        archive: WillV2Archive::parse(&graphics_bytes).unwrap(),
        archive_name: graphics_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect(),
        notices: vec![],
        cached_images: BTreeMap::new(),
        scene_snapshot: vec![],
        injected_capture: false,
        selected_effect: None,
        special_resets: 0,
        next_archive: if include_next_layer {
            Some(PathBuf::from(
                env::var_os("ADVHD_NEXT_GRAPHICS_ARCHIVE_PATH").unwrap(),
            ))
        } else {
            None
        },
        next_resource: graphics_names[1].clone(),
    };
    let mut scene: SceneState<StandardGraphic<ImagePayload>, ()> = Default::default();
    // Explicit initial-state fixture, not a save-state importer. The observed
    // prefix writes its numeric inputs before using them. Capture is injected.
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&program, vec![false; 2048], vec![0.0; 64], 0).unwrap(),
        8,
    );
    let mut audio = include_bgm.then(|| OpeningAudioFixture {
        archive: PathBuf::from(
            env::var_os("ADVHD_BGM_ARCHIVE_PATH").expect("Lua-resolved Bgm archive"),
        ),
        voice: None,
        se_archive: include_sound.then(|| {
            PathBuf::from(env::var_os("ADVHD_SE_ARCHIVE_PATH").expect("Lua-resolved Se archive"))
        }),
        sounds: BTreeMap::new(),
        voice_key: "char".encode_utf16().collect(),
        other_voice_key: "bgv".encode_utf16().collect(),
        bgm_cut: 100,
        skip: false,
        mute: false,
        associated_scene_objects: 0,
        stored_sound_associations: 0,
        detached_sounds: Vec::new(),
    });
    let mut opening_instructions = BTreeMap::new();
    let mut opening_decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    while let Some(i) = opening_decoder.next_instruction().unwrap() {
        opening_instructions.insert(i.pc, i);
    }
    #[derive(Clone)]
    struct NameFixture {
        text: Vec<u16>,
        visible: bool,
        calls: Vec<&'static str>,
    }
    impl advhd_vm::SpeakerHost for NameFixture {
        type Error = ();
        fn translation_enabled(&self) -> bool {
            false
        }
        fn clear_name_component_and_hide(&mut self) -> Result<(), ()> {
            self.text.clear();
            self.calls.push("clear_name_component");
            self.visible = false;
            self.calls.push("nameWindowVisible(false)");
            Ok(())
        }
    }
    // Explicit CPU fixture, not a loaded UI component or an executed Lua callback.
    let mut name_host = NameFixture {
        text: vec![65],
        visible: true,
        calls: vec![],
    };
    // CPU message adapter, with explicit observed normal-mode configuration.
    // It retains real state; it does not call Lua or create GPU glyphs.
    #[derive(Clone)]
    struct MessageComponent {
        text: Vec<u16>,
        active: bool,
        read_color: bool,
    }
    #[derive(Clone)]
    struct OpeningCheckpoint<'p, 'b> {
        vm: NativeScriptVm<'p, 'b>,
        scene: SceneState<StandardGraphic<ImagePayload>, ()>,
        audio: OpeningAudioFixture,
        read: BTreeMap<Vec<u16>, ReadLines>,
        pending: Vec<TextHistoryEntry>,
        current: TextSubmission,
        name: NameFixture,
        message: MessageComponent,
        captured_scene: Vec<GraphicIdentity>,
        capture_present: bool,
        selected_effect: Option<(u16, u8)>,
        special_resets: usize,
    }
    struct MessageHost<'a> {
        script: &'a str,
        scene: &'a SceneState<StandardGraphic<ImagePayload>, ()>,
        audio: &'a OpeningAudioFixture,
        name: &'a NameFixture,
        graphics: &'a Host<'a>,
        component: &'a mut MessageComponent,
        calls: &'a mut Vec<&'static str>,
    }
    impl<'p, 'b: 'p> TextHost<'p, 'b> for MessageHost<'_> {
        type Error = &'static str;
        type Checkpoint = Option<Rc<OpeningCheckpoint<'p, 'b>>>;
        fn decode_text(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error> {
            encoding_rs::GBK
                .decode_without_bom_handling_and_without_replacement(bytes)
                .ok_or("invalid GBK text")
                .map(|s| s.encode_utf16().collect())
        }
        fn prepare_unvoiced_text(
            &self,
            text: &TextSubmission,
        ) -> Result<TextHistoryContext<Self::Checkpoint>, Self::Error> {
            if text.script != self.script.encode_utf16().collect::<Vec<_>>()
                || self.audio.skip
                || self.audio.mute
                || self.audio.associated_scene_objects != 0
                || self.audio.stored_sound_associations != 0
                || self
                    .audio
                    .sounds
                    .keys()
                    .any(|n| n == &text.voice_slot || n == &self.audio.other_voice_key)
            {
                return Err("unsupported message configuration or voice association");
            }
            // This fixture represents the live normal branch: translation/auto/
            // overrides absent, message configuration exists, engine E0=0.
            // No previous source checkpoint before this first message.
            Ok(TextHistoryContext {
                mode: 0,
                source_checkpoint: None,
                metadata_index: 0,
            })
        }
        fn submit_and_capture(
            &mut self,
            vm: &NativeScriptVm<'p, 'b>,
            text: &TextState<Self::Checkpoint>,
        ) -> Result<Self::Checkpoint, Self::Error> {
            if vm.location().origin != Some(self.script) {
                return Err("script identity mismatch");
            }
            let current = text.current.clone().unwrap();
            let message = MessageComponent {
                text: current.markup.text.clone(),
                active: true,
                read_color: current.was_read,
            };
            let saved = OpeningCheckpoint {
                vm: vm.clone(),
                scene: self.scene.clone(),
                audio: self.audio.clone(),
                read: text.read_lines.clone(),
                pending: text.history.pending().to_vec(),
                current,
                name: self.name.clone(),
                message: message.clone(),
                captured_scene: self.graphics.scene_snapshot.clone(),
                capture_present: self.graphics.injected_capture,
                selected_effect: self.graphics.selected_effect,
                special_resets: self.graphics.special_resets,
            };
            *self.component = message;
            self.calls.extend([
                "setMessageColor(previous_read)",
                "submit_text",
                "activate_text",
                "capture_checkpoint",
            ]);
            Ok(Some(Rc::new(saved)))
        }
    }
    let mut text_state = TextState::default();
    let script_units: Vec<u16> = script_identity.encode_utf16().collect();
    // Derive addressable IDs from the actual decoded script, not a story constant.
    let line_count = opening_instructions
        .values()
        .filter(|i| i.opcode == 0x14)
        .map(|i| {
            advhd_script::native_text::TextParameters::parse(i.operands)
                .unwrap()
                .line_id
        })
        .max()
        .unwrap()
        .checked_add(1)
        .unwrap();
    text_state
        .read_lines
        .insert(script_units.clone(), ReadLines::new(line_count));
    let mut message = MessageComponent {
        text: vec![],
        active: false,
        read_color: false,
    };
    let mut message_calls = vec![];
    let mut executed = vec![];
    let mut shake_draws = Vec::new();
    let mut shake_completions = 0;
    for _ in 0..1000 {
        let location = vm.location();
        if include_next_layer
            && location.pc
                == if include_layer_order {
                    extended_stop
                } else if include_pna_play {
                    668
                } else if include_pna {
                    635
                } else if include_sound {
                    541
                } else if include_bgm {
                    442
                } else {
                    404
                }
        {
            break;
        }
        if location.opcode == Some(0x14) {
            let mut text_host = MessageHost {
                script: &script_identity,
                scene: &scene,
                audio: audio.as_ref().unwrap(),
                name: &name_host,
                graphics: &host,
                component: &mut message,
                calls: &mut message_calls,
            };
            let result = vm
                .step_text(&mut text_state, &mut text_host, &script_units)
                .unwrap();
            assert!(matches!(result, ScriptStepOutcome::TextDispatched(_)));
            executed.push(0x14);
            continue;
        }
        if location.opcode == Some(0x15) {
            vm.step_speaker(&mut name_host).unwrap();
            executed.push(0x15);
            continue;
        }
        if location.opcode == Some(0x67) {
            vm.step_scene_shake(TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            })
            .unwrap();
            executed.push(0x67);
            continue;
        }
        if location.opcode == Some(0x29) {
            vm.step_audio_stop(
                audio.as_mut().unwrap(),
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x29);
            continue;
        }
        if location.opcode == Some(0x3f) {
            vm.step_layer_order(
                &mut scene,
                |bytes| host.decode_layer_name(bytes),
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x3f);
            continue;
        }
        if include_pna_play && location.opcode == Some(0x52) {
            vm.step_pna_playback(
                &mut scene,
                &mut host,
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
                16,
            )
            .unwrap();
            executed.push(0x52);
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForPnaAnimation
            );
            assert_eq!(vm.consume_pna_events(), 0);
            let mut selected = Vec::new();
            let mut completed = false;
            for _ in 0..1000 {
                let count = vm.advance_pna_animations(&mut scene, 16);
                let graphic = &scene
                    .layer(&"st02".encode_utf16().collect::<Vec<_>>())
                    .unwrap()
                    .payload;
                let track = graphic
                    .pna
                    .as_ref()
                    .unwrap()
                    .track(&"st02_ANIME".encode_utf16().collect::<Vec<_>>())
                    .unwrap();
                let frame = track.current_frame().unwrap();
                if selected.last() != Some(&frame) {
                    selected.push(frame);
                }
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForPnaAnimation
                );
                if count != 0 {
                    assert_eq!(count, 1);
                    assert_eq!(vm.consume_pna_events(), 1);
                    completed = true;
                    break;
                }
                assert_eq!(vm.consume_pna_events(), 0);
            }
            assert!(completed, "PNA clock exceeded frame budget");
            assert_eq!(selected, [0, 1, 2, 3]);
            assert_eq!(vm.consume_pna_events(), 0);
            println!("OPENING_PNA_PLAY selected_frames={selected:?} normal_clock=true event_type=10 completion_injected=false renderer=false");
            continue;
        }
        if include_pna && location.opcode == Some(0x51) {
            vm.step_pna_key(
                &mut scene,
                |bytes| {
                    if !bytes.is_ascii() {
                        return Err("fixture only supports ASCII names");
                    }
                    Ok(bytes.iter().map(|&b| b as u16).collect())
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x51);
            continue;
        }
        if include_pna && location.opcode == Some(0x34) {
            vm.step_pna_graphics(
                &mut scene,
                &mut host,
                GraphicsHostState {
                    capture_object_present: true,
                    notification_enabled: true,
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x34);
            continue;
        }
        if include_sound && location.opcode == Some(0x6e) {
            vm.step_named_string(
                |bytes| {
                    if !bytes.is_ascii() {
                        return Err("fixture requires ASCII named strings");
                    }
                    Ok(bytes.iter().map(|&b| b as u16).collect())
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x6e);
            continue;
        }
        if include_sound && location.opcode == Some(0x28) {
            // This fixture currently creates only standard graphics; reject
            // unexpected associations instead of claiming the actor scan works.
            assert!(scene.layer_order().iter().all(|n| scene
                .layer(n)
                .unwrap()
                .associated_name
                .is_empty()));
            vm.step_sound(audio.as_mut().unwrap()).unwrap();
            executed.push(0x28);
            continue;
        }
        if include_bgm && location.opcode == Some(0x1e) {
            vm.step_bgm(audio.as_mut().unwrap()).unwrap();
            executed.push(0x1e);
            continue;
        }
        if include_next_layer && matches!(location.opcode, Some(0x47 | 0x48 | 0x57)) {
            let animation_outcome = vm
                .step_animation(
                    &mut scene,
                    |name| {
                        if name.is_ascii() {
                            Ok(name.iter().map(|&b| u16::from(b)).collect())
                        } else {
                            Err("fixture only supports observed ASCII names".to_string())
                        }
                    },
                    || host.prepare_transition_resources(),
                )
                .unwrap();
            executed.push(location.opcode.unwrap());
            if matches!(
                animation_outcome,
                ScriptStepOutcome::AnimationDispatched {
                    batch_end: true,
                    ..
                }
            ) {
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForAnimation
                );
                assert_eq!(
                    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap(),
                    0
                );
                let mut completed = false;
                for _ in 0..1000 {
                    let count = vm.advance_animations(&mut scene, 16, 16, -1);
                    if vm.advance_transition(16).completion_event {
                        assert!(vm.consume_transition_completion(&mut host, true));
                    }
                    assert_eq!(
                        vm.step(|_| None).unwrap(),
                        ScriptStepOutcome::WaitingForAnimation
                    );
                    if count != 0 {
                        assert_eq!(count, 1);
                        assert_eq!(
                            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                                .unwrap(),
                            1
                        );
                        completed = true;
                        break;
                    }
                    assert_eq!(
                        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                            .unwrap(),
                        0
                    );
                }
                assert!(completed, "animation exceeded bounded frame budget");
            }
            continue;
        }
        if include_transition && location.opcode == Some(0x65) {
            host.scene_snapshot = scene
                .layer_order()
                .iter()
                .map(|name| scene.layer(name).unwrap().payload.identity.clone())
                .collect();
            let previous_resets = host.special_resets;
            let settings = TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            };
            assert!(matches!(
                vm.step_transition(&mut host, settings).unwrap(),
                ScriptStepOutcome::TransitionDispatched {
                    started: true,
                    batch_end: true,
                    ..
                }
            ));
            let transition_parameters = advhd_script::native_effects::TransitionParameters::parse(
                opening_instructions[&location.pc].operands,
            )
            .unwrap();
            if transition_parameters.mode == 0 {
                // Mode zero starts the controller and ends this batch, but
                // does not register a wait. No completion event is invented.
                assert_eq!(
                    host.selected_effect,
                    Some((
                        transition_parameters.effect_index as u16,
                        transition_parameters.style
                    ))
                );
                assert!(!vm.consume_transition_completion(&mut host, true));
                executed.push(0x65);
                continue;
            }
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert!(!vm.consume_transition_completion(&mut host, true));
            let mut completed = false;
            for _ in 0..1000 {
                let tick = vm.advance_transition(16);
                if tick.completion_event {
                    completed = true;
                    break;
                }
            }
            assert!(completed, "transition exceeded bounded frame budget");
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert!(vm.consume_transition_completion(&mut host, true));
            assert_eq!(
                host.selected_effect,
                Some((
                    transition_parameters.effect_index as u16,
                    transition_parameters.style
                ))
            );
            assert!(host.injected_capture); // normal completion does not clear capture
            assert_eq!(host.special_resets, previous_resets + 1);
            executed.push(0x65);
            continue;
        }
        if include_transition && matches!(location.opcode, Some(0x11 | 0x12)) {
            vm.step_timer(
                |name| host.decode_layer_name(name),
                TimerSettings {
                    speed: 0,
                    fast: false,
                },
            )
            .unwrap();
            if location.opcode == Some(0x12) {
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForTimer
                );
                if extended_stop > 1207 {
                    let mut completed = false;
                    for _ in 0..1000 {
                        if vm.advance_scene_shake(16) {
                            shake_completions += 1;
                        }
                        if let Some(shake) = vm.scene_shake() {
                            assert!(shake
                                .draw_offset(1, || panic!("wrong stage consumed RNG"))
                                .is_none());
                            let mut random = [0, 19].into_iter();
                            if let Some(offset) = shake.draw_offset(2, || random.next().unwrap()) {
                                shake_draws.push(offset);
                            }
                        }
                        vm.advance_animations(&mut scene, 16, 16, -1);
                        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                            .unwrap();
                        if vm.advance_transition(16).completion_event {
                            assert!(vm.consume_transition_completion(&mut host, true));
                        }
                        if vm.advance_timers(16) != 0 {
                            assert_eq!(vm.consume_timer_events(), 1);
                            completed = true;
                            break;
                        }
                        assert_eq!(vm.consume_timer_events(), 0);
                    }
                    assert!(completed, "timer exceeded frame budget");
                } else {
                    for _ in 0..31 {
                        vm.advance_animations(&mut scene, 16, 16, -1);
                    }
                    vm.advance_animations(&mut scene, 3, 16, -1);
                    assert_eq!(vm.advance_timers(499), 0);
                    assert_eq!(vm.consume_timer_events(), 0);
                    vm.advance_animations(&mut scene, 1, 16, -1);
                    assert_eq!(vm.advance_timers(1), 1);
                    assert_eq!(
                        vm.step(|_| None).unwrap(),
                        ScriptStepOutcome::WaitingForTimer
                    );
                    assert_eq!(vm.consume_timer_events(), 1);
                }
            }
            executed.push(location.opcode.unwrap());
            continue;
        }
        let outcome = vm.step_with_graphics(
            &mut scene,
            &mut host,
            GraphicsHostState {
                capture_object_present: true,
                notification_enabled: true,
            },
            |name| {
                if name == call_name {
                    Some(&called)
                } else if include_pna && name == b"ANA039A" {
                    Some(&pna_call)
                } else {
                    None
                }
            },
        );
        match outcome {
            Ok(ScriptStepOutcome::MessageWindowRequested(request)) => {
                assert_eq!(request.raw, [0, 0]);
                assert_eq!(
                    vm.message_window_applied(request.id, true).unwrap(),
                    MessageWindowProgress::WaitingForEffect
                );
                vm.message_window_effect_changed(request.id, false).unwrap();
                executed.push(0x16);
            }
            Ok(ScriptStepOutcome::SceneCaptureRequested(request)) => {
                if include_transition && !include_next_layer && location.pc == 106 {
                    break;
                }
                assert!(
                    location.pc == 3
                        || (include_next_layer && location.pc == 106)
                        || (include_sound && location.pc == 485)
                        || (include_layer_order && location.pc == 668)
                        || (extended_stop > 1207
                            && matches!(location.pc, 1207 | 1548 | 1650 | 1821 | 1919))
                );
                host.injected_capture = true;
                vm.scene_captured(request.id).unwrap(); // test-only injected completion
                executed.push(0x64);
            }
            Ok(_) => executed.push(location.opcode.unwrap()),
            Err(GraphicsStepError::Session(SessionError::Control(
                VmError::UnsupportedOpcode {
                    pc: 67,
                    opcode: 0x65,
                },
            ))) => break,
            other => panic!("unexpected opening result at {location:?}: {other:?}"),
        }
    }
    let mut expected = vec![0x16, 0x64, 0x37, 0x33, 0x04, 0x3f, 0x05, 0x46];
    if include_transition {
        expected.extend([0x65, 0x11, 0x12]);
    }
    if include_next_layer {
        expected.extend([
            0x64, 0x37, 0x33, 0x0b, 0x0b, 0x04, 0x3f, 0x05, 0x09, 0x09, 0x09, 0x09, 0x46, 0x46,
            0x65, 0x45, 0x09, 0x09, 0x45, 0x09, 0x09, 0x47, 0x48, 0x57,
        ]);
    }
    if include_bgm {
        expected.extend([0x1e, 0x0b]);
        let (_, _, voice) = audio.as_mut().unwrap().voice.as_mut().unwrap();
        assert_eq!(voice.clip().frames(), 4_874_210);
        assert_eq!(voice.position_frames(), 0);
        assert_eq!(voice.read_into(&mut [0; 2048]).unwrap(), 2048);
        assert_eq!(voice.position_frames(), 1024);
        assert_eq!(voice.remaining_replays(), -1);
        assert!(!voice.finished());
        println!("OPENING_BGM resource=original decoded=true pcm_pull_frames=1024 device_output=false completion_injected=false");
    }
    if include_sound {
        expected.extend([0x28, 0x64, 0x37, 0x6e, 0x6e]);
        let audio = audio.as_mut().unwrap();
        assert_eq!(
            audio.sounds.len(),
            if extended_stop > 1770 {
                0
            } else if extended_stop > 1207 {
                2
            } else if extended_stop > 1187 {
                0
            } else {
                1
            }
        );
        assert_eq!(
            vm.named_strings()
                .get(&"@ANIMATION_SETKEY".encode_utf16().collect::<Vec<_>>())
                .unwrap(),
            "st02".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(
            vm.named_strings()
                .get(&"@ANIMATION_KEY".encode_utf16().collect::<Vec<_>>())
                .unwrap(),
            "st02_ANIME".encode_utf16().collect::<Vec<_>>()
        );
        let sound = if extended_stop > 1187 {
            if extended_stop <= 1207 {
                assert!(audio.sounds.is_empty());
            }
            assert_eq!(
                audio.detached_sounds.len(),
                if extended_stop > 1770 { 3 } else { 1 }
            );
            let (sound, fade) = &mut audio.detached_sounds[0];
            let fade = fade.as_ref().expect("positive native fade");
            assert_eq!(fade.tick(0).gain, 1.0);
            assert_eq!(fade.tick(250).gain, 0.5);
            assert!(!fade.tick(499).finished);
            assert!(fade.tick(500).finished);
            sound
        } else {
            audio.sounds.values_mut().next().unwrap()
        };
        let sound_frames = sound.voice.clip().frames();
        assert_eq!(
            sound_frames,
            if extended_stop <= 791 { 10848 } else { 51467 }
        );
        assert_eq!(sound.voice.position_frames(), 0);
        let mut output = vec![0; sound_frames * 2 + 2];
        assert_eq!(
            sound.voice.read_into(&mut output).unwrap(),
            sound_frames * 2
        );
        assert!(output.iter().any(|&v| v != 0));
        assert!(sound.voice.finished());
        assert!(sound.associated_name.is_empty());
        assert_eq!((sound.associated_context, sound.associated_value), (0, 0.0));
        assert!(!audio.voice.as_ref().unwrap().2.finished());
        println!("OPENING_SOUND resource=original pcm_frames={sound_frames} separate_bgm_retained=true offline_pull=true device_output=false completion_injected=false");
    }
    if include_pna {
        expected.extend([
            0x34, 0x04, 0x04, 0x3f, 0x05, 0x51, 0x51, 0x51, 0x51, 0x05, 0x46, 0x6e,
        ]);
    }
    if include_pna_play {
        expected.push(0x52);
    }
    if include_layer_order {
        expected.extend([
            0x64, 0x37, 0x33, 0x04, 0x3f, 0x05, 0x46, 0x33, 0x04, 0x3f, 0x05, 0x46,
        ]);
    }
    if extended_stop > 791 {
        expected.extend([
            0x65, 0x28, 0x45, 0x47, 0x47, 0x47, 0x47, 0x47, 0x47, 0x48, 0x11, 0x12,
        ]);
    }
    if extended_stop > 1187 {
        expected.extend([0x29, 0x29]);
    }
    if extended_stop > 1207 {
        expected.extend([
            0x64, 0x37, 0x33, 0xb, 0xb, 0x4, 0x3f, 0x5, 0x9, 0x9, 0x9, 0x9, 0x46, 0x46, 0x65, 0x45,
            0x9, 0x9, 0x45, 0x9, 0x9, 0x47, 0x48, 0x57, 0x28, 0x64, 0x33, 0x4, 0x3f, 0x5, 0x46,
            0x65, 0x11, 0x12, 0x64, 0x33, 0x4, 0x3f, 0x5, 0x46, 0x65, 0x28,
        ]);
    }
    if extended_stop > 1770 {
        expected.extend([
            0x67, 0x11, 0x12, 0x64, 0x37, 0x33, 0x4, 0x3f, 0x5, 0x46, 0x65, 0x29, 0x29, 0x64, 0x37,
            0x33, 0xb, 0xb, 0x4, 0x3f, 0x5, 0x9, 0x9, 0x9, 0x9, 0x46, 0x46, 0x65, 0x45, 0x9, 0x9,
            0x45, 0x9, 0x9, 0x47, 0x48, 0x57,
        ]);
    }
    if extended_stop > 2217 {
        expected.push(0x15);
        assert!(name_host.text.is_empty());
        assert!(!name_host.visible);
        assert_eq!(
            name_host.calls,
            ["clear_name_component", "nameWindowVisible(false)"]
        );
        assert!(vm.speaker_name().is_empty());
    }
    if extended_stop > 2220 {
        expected.push(0x14);
    }
    assert_eq!(executed, expected);
    assert_eq!(
        vm.control().pc(),
        if include_next_layer {
            if include_layer_order {
                extended_stop
            } else if include_pna_play {
                668
            } else if include_pna {
                635
            } else if include_sound {
                541
            } else if include_bgm {
                442
            } else {
                404
            }
        } else if include_transition {
            106
        } else {
            67
        }
    );
    assert_eq!(vm.depth(), 0);
    if extended_stop == 2278 {
        let wait = TextWait {
            from: 2220,
            next_pc: 2278,
        };
        assert_eq!(vm.pending_text(), Some(wait));
        assert_eq!(
            message_calls,
            [
                "setMessageColor(previous_read)",
                "submit_text",
                "activate_text",
                "capture_checkpoint"
            ]
        );
        assert!(message.active && !message.read_color);
        assert!(message.text.contains(&10));
        assert!(message.text.iter().any(|&c| c > 0x7f));
        let current = text_state.current.as_ref().unwrap();
        assert_eq!(current.line_id, 0);
        assert!(!current.was_read && !current.had_history);
        assert!(current.markup.input_wait && current.markup.page_marker);
        assert_eq!(text_state.history.records().len(), 1);
        assert!(text_state.history.pending().is_empty());
        assert!(text_state.history.previous().unwrap().checkpoint.is_none());
        let saved = text_state.history.records()[0].checkpoint.as_ref().unwrap();
        assert_eq!(saved.vm.location(), vm.location());
        assert_eq!(saved.vm.pending_text(), Some(wait));
        assert_eq!(saved.pending, text_state.history.records()[0].entries);
        assert_eq!(saved.current, *current);
        assert!(saved.read[&script_units].was_read(0).unwrap());
        assert_eq!(saved.scene.layer_order(), scene.layer_order());
        assert_eq!(saved.message.text, message.text);
        assert!(saved.message.active && !saved.name.visible && saved.name.text.is_empty());
        assert_eq!(saved.captured_scene, host.scene_snapshot);
        assert_eq!(saved.capture_present, host.injected_capture);
        assert_eq!(saved.selected_effect, host.selected_effect);
        assert_eq!(saved.special_resets, host.special_resets);
        assert_eq!(saved.audio.detached_sounds.len(), 3);
        let mut restored = saved.vm.clone();
        assert_eq!(
            restored.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.step_with_scene(&mut scene, |_| None).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.step_speaker(&mut name_host).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.run(100, |_| None, |_| {}).stop,
            RunStop::WaitingForText(wait)
        );
        assert_eq!(vm.control().pc(), 2278);
        println!("OPENING_TEXT_WAIT from_pc=0 text_pc=2220 waiting_pc=2278 read_id=0 history_records=1 checkpoint=retained_cpu_state restored_wait=true input_completion=false rendered=false device_output=false");
    }
    if extended_stop == 2220 {
        // Synchronous in-memory component snapshots. This is not yet a full
        // text checkpoint: message objects and history are not dispatched here.
        let saved_vm = vm.clone();
        let mut saved_scene = scene.clone();
        let mut saved_audio = audio.as_ref().unwrap().clone();
        assert_eq!(saved_vm.location(), vm.location());
        assert_eq!(saved_scene.layer_order(), scene.layer_order());
        let name = &scene.layer_order()[0];
        assert_eq!(
            saved_scene.layer(name).unwrap().payload.vectors,
            scene.layer(name).unwrap().payload.vectors
        );
        saved_scene.clear_all_layers();
        assert_eq!(scene.layer_order().len(), 1);
        let original_voice = &audio.as_ref().unwrap().voice.as_ref().unwrap().2;
        let saved_voice = &mut saved_audio.voice.as_mut().unwrap().2;
        assert_eq!(
            saved_voice.position_frames(),
            original_voice.position_frames()
        );
        let before = original_voice.position_frames();
        assert_eq!(saved_voice.read_into(&mut [0; 2]).unwrap(), 2);
        assert_eq!(original_voice.position_frames(), before);
        assert_eq!(saved_voice.position_frames(), before + 1);
        assert_eq!(saved_audio.detached_sounds.len(), 3);
        println!("OPENING_COMPONENT_CHECKPOINT pc=2220 scene_and_pcm_independent=true full_runtime_checkpoint=false text_wait_reached=false");
    }
    if extended_stop > 1770 {
        assert_eq!(
            scene.layer_order(),
            ["st01".encode_utf16().collect::<Vec<_>>()]
        );
        let graphic = &scene.layer(&scene.layer_order()[0]).unwrap().payload;
        for (actual, expected) in graphic.vectors[0].iter().zip([-260.0, -40.0, 0.0]) {
            assert!((*actual - expected).abs() < 0.001);
        }
        assert_eq!(graphic.vectors[2], [1.2, 1.2, 0.0]);
        assert_eq!(shake_completions, 1);
        assert!(!shake_draws.is_empty());
        assert!(shake_draws.iter().all(|v| v == &[-10.0, 9.0]));
        assert!(!vm.scene_shake().unwrap().active());
        println!("OPENING_SHAKE frames={} normal_clock=true completion_injected=false rng=test_samples renderer=false",shake_draws.len());
    } else if extended_stop > 1207 {
        assert_eq!(
            scene.layer_order(),
            ["st01", "st02", "st03"].map(|n| n.encode_utf16().collect::<Vec<_>>())
        );
        let layer = &scene
            .layer(&"st01".encode_utf16().collect::<Vec<_>>())
            .unwrap()
            .payload;
        for (actual, expected) in layer.vectors[0].iter().zip([100.0, -740.0, 0.0]) {
            assert!((*actual - expected).abs() < 0.001);
        }
        assert_eq!(layer.vectors[2], [1.2, 1.2, 0.0]);
        assert_eq!(
            scene
                .layer(&"st03".encode_utf16().collect::<Vec<_>>())
                .unwrap()
                .payload
                .option,
            6
        );
    } else if include_layer_order {
        assert_eq!(
            scene.layer_order(),
            [
                "st09".encode_utf16().collect::<Vec<_>>(),
                "st10".encode_utf16().collect()
            ]
        );
        for name in scene.layer_order() {
            let graphic = &scene.layer(name).unwrap().payload;
            assert_eq!(graphic.kind, GraphicKind::Standard);
            assert_eq!(graphic.payload.size(), (1280, 720));
            if extended_stop <= 791 || name == &"st09".encode_utf16().collect::<Vec<_>>() {
                assert_eq!(graphic.vectors[0], [0.0; 3]);
            } else {
                assert!(graphic.vectors[0].iter().all(|v| v.is_finite()));
                assert!(graphic
                    .animations
                    .contains(&"ST_QUAKE".encode_utf16().collect::<Vec<_>>()));
                assert_ne!(graphic.vectors[0], [0.0; 3]);
            }
        }
    } else if include_pna {
        assert_eq!(
            scene.layer_order(),
            &["st02".encode_utf16().collect::<Vec<_>>()]
        );
        let layer = scene.layer(&scene.layer_order()[0]).unwrap();
        assert_eq!(layer.payload.kind, GraphicKind::Pna);
        assert!(layer.payload.enabled);
        assert_eq!(layer.payload.option, 1);
        let ImagePayload::Pna {
            canvas,
            images,
            prepared,
        } = &layer.payload.payload
        else {
            panic!("wrong layer kind")
        };
        assert_eq!(*canvas, (1280, 720));
        assert_eq!(images.len(), 4);
        assert!(images
            .iter()
            .all(|p| (p.width(), p.height()) == (1280, 720)));
        let track = layer
            .payload
            .pna
            .as_ref()
            .unwrap()
            .track(&"st02_ANIME".encode_utf16().collect::<Vec<_>>())
            .unwrap();
        assert_eq!(track.unique_frames(), &[0, 1, 2, 3]);
        assert_eq!(
            track.keys().iter().map(|k| k.fraction).collect::<Vec<_>>(),
            if include_pna_play {
                vec![0.0, 0.25, 0.5, 0.75, 1.0]
            } else {
                vec![0.0, 0.25, 0.5, 0.75]
            }
        );
        assert_eq!(
            prepared.as_slice(),
            if include_pna_play {
                &[0, 1, 2, 3][..]
            } else {
                &[][..]
            }
        );
        println!(
            "OPENING_PNA decoded_images=4 initial_children=0 registered_keys=4 renderer=false"
        );
    } else if include_sound {
        assert!(scene.layer_order().is_empty());
    } else {
        assert_eq!(scene.layer_order().len(), 1);
        let layer = scene.layer(&scene.layer_order()[0]).unwrap();
        if !include_next_layer {
            assert_eq!(layer.payload.payload.size(), (1280, 720));
            assert_eq!(layer.payload.vectors[0], [0.0; 3]);
        } else {
            for (actual, expected) in layer.payload.vectors[0].iter().zip([-1080.0, -610.0, 0.0]) {
                assert!((*actual - expected).abs() < 0.001);
            }
            assert!(!layer
                .payload
                .animations
                .contains(&"effect01".encode_utf16().collect::<Vec<_>>()));
            assert_eq!(layer.payload.vectors[2], [0.85, 0.85, 0.0]);
            assert!(vm.control().flags()[1500] && vm.control().flags()[1632]);
            assert_eq!(&vm.control().numbers()[10..14], &[1.0; 4]);
        }
    }
    println!("OPENING_STATE_TRACE from_pc=0 resumed_pc={} transition_fixture={} host_events=injected resource=original rendered=false native_prefetch=false text_wait_reached={}", vm.control().pc(), include_transition, vm.pending_text().is_some());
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

fn read_index_prefix(file: &mut File) -> io::Result<(Vec<u8>, u64)> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let length = file.metadata()?.len();
    let mut header = [0; 8];
    file.read_exact(&mut header)?;
    let index_size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if index_size > 16 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "test index limit exceeded",
        ));
    }
    let mut prefix = vec![0; 8 + index_size];
    prefix[..8].copy_from_slice(&header);
    file.read_exact(&mut prefix[8..])?;
    Ok((prefix, length))
}

fn streamed_resource_payload(path: &Path, name: &str) -> io::Result<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut file = File::open(path)?;
    let (prefix, length) = read_index_prefix(&mut file)?;
    let index = advhd_archive::WillV2Index::parse(&prefix, length)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let entries: Vec<_> = index
        .entries()
        .iter()
        .filter(|e| e.name().eq_ignore_ascii_case(name))
        .collect();
    if entries.len() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected one resource entry",
        ));
    }
    let entry = entries[0];
    if entry.payload_size() > 64 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "test resource payload limit exceeded",
        ));
    }
    file.seek(SeekFrom::Start(entry.payload_offset() as u64))?;
    let mut payload = vec![0; entry.payload_size()];
    file.read_exact(&mut payload)?;
    println!(
        "STREAMED_RESOURCE archive_bytes={length} index_bytes={} payload_bytes={}",
        prefix.len(),
        payload.len()
    );
    Ok(payload)
}

// Explicit unity-volume, full-clip state fixture. Routing comes from the
// externally evaluated original Lua; this is not a production Lua adapter.
#[derive(Clone)]
struct OpeningAudioFixture {
    archive: PathBuf,
    voice: Option<(Vec<u16>, Vec<u16>, advhd_audio::PcmVoice)>,
    se_archive: Option<PathBuf>,
    sounds: BTreeMap<Vec<u16>, FixtureSound>,
    voice_key: Vec<u16>,
    other_voice_key: Vec<u16>,
    bgm_cut: i32,
    skip: bool,
    mute: bool,
    associated_scene_objects: usize,
    stored_sound_associations: usize,
    detached_sounds: Vec<(FixtureSound, Option<advhd_audio::FadeOut>)>,
}
impl advhd_vm::BgmHost for OpeningAudioFixture {
    type Error = String;
    fn decode_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, String> {
        if !bytes.is_ascii() {
            return Err("fixture requires ASCII name".into());
        }
        Ok(bytes.iter().map(|&b| b as u16).collect())
    }
    fn resolve_resource_name(&mut self, bytes: &[u8]) -> Result<Vec<u16>, String> {
        if bytes.contains(&b'/') || bytes.contains(&b'\\') || !bytes.contains(&b'.') {
            return Err("fixture only verifies an already normalized filename".into());
        }
        self.decode_slot(bytes)
    }
    fn configuration_volume(&mut self, _: &[u16]) -> Result<i32, String> {
        Ok(100)
    }
    fn same_resource(&mut self, slot: &[u16], resource: &[u16]) -> Result<bool, String> {
        Ok(self
            .voice
            .as_ref()
            .is_some_and(|(s, r, _)| s == slot && r == resource))
    }
    fn resolve_archive(&mut self, slot: &[u16], _: &[u16]) -> Result<Vec<u16>, String> {
        let slot = String::from_utf16(slot).map_err(|e| e.to_string())?;
        let path = match slot.as_str() {
            "bgm01" => &self.archive,
            "se01" | "se02" => self.se_archive.as_ref().ok_or("Se route not provided")?,
            _ => return Err("fixture has no Lua route for this slot".into()),
        };
        Ok(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect())
    }
    fn update_volume(&mut self, _: &[u16], volume: i32, level: i16) -> Result<(), String> {
        if volume != 100 || level != 10 {
            return Err("fixture only supports unchanged unity volume".into());
        }
        Ok(())
    }
    fn start(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        p: advhd_vm::BgmStart,
    ) -> Result<(), String> {
        if p.configuration_volume != 100
            || p.level != 10
            || p.first_positive
            || p.first_ticks != 0
            || p.second_ticks != 0
            || p.control_u8 != 1
            || p.control_u32 != 0
        {
            return Err("fixture does not implement fade, delay, gain or seek controls".into());
        }
        let expected: Vec<u16> = self
            .archive
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect();
        if archive != expected {
            return Err("archive identity mismatch".into());
        }
        let resource_name = String::from_utf16(resource).map_err(|e| e.to_string())?;
        let bytes =
            streamed_resource_payload(&self.archive, &resource_name).map_err(|e| e.to_string())?;
        let clip = advhd_audio::PcmClip::decode_vorbis(&bytes, 44_100 * 60 * 10)
            .map_err(|e| format!("{e:?}"))?;
        let voice =
            advhd_audio::PcmVoice::new(clip, p.control_i16).map_err(|e| format!("{e:?}"))?;
        self.voice = Some((slot.to_vec(), resource.to_vec(), voice));
        Ok(())
    }
}

#[derive(Clone)]
struct FixtureSound {
    voice: advhd_audio::PcmVoice,
    associated_name: Vec<u16>,
    associated_context: i32,
    associated_value: f32,
}
impl advhd_vm::SoundHost for OpeningAudioFixture {
    fn prepare_unassociated_sound(&mut self, slot: &[u16], _: &[u16]) -> Result<(), String> {
        let contains = |key: &[u16]| key.is_empty() || slot.windows(key.len()).any(|w| w == key);
        if self.skip
            || self.mute
            || self.bgm_cut != 100
            || self.associated_scene_objects != 0
            || self.stored_sound_associations != 0
            || contains(&self.voice_key)
            || contains(&self.other_voice_key)
        {
            return Err("unsupported sound context".into());
        }
        Ok(())
    }
    fn start_unassociated_sound(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        p: advhd_vm::SoundStart,
    ) -> Result<(), String> {
        if p.configuration_volume != 100
            || p.level != 10
            || p.first_nonzero
            || p.first_ticks != 0
            || p.second_ticks != 0
            || p.control_a != 0
            || p.control_b != 0
            || p.control_u8 != 1
            || p.control_u32 != 0
        {
            return Err("unsupported sound device controls".into());
        }
        let path = self.se_archive.as_ref().ok_or("Se archive not supplied")?;
        let expected: Vec<u16> = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect();
        if archive != expected {
            return Err("sound archive identity mismatch".into());
        }
        let name = String::from_utf16(resource).map_err(|e| e.to_string())?;
        let bytes = streamed_resource_payload(path, &name).map_err(|e| e.to_string())?;
        let clip = advhd_audio::PcmClip::decode_vorbis(&bytes, 44_100 * 60 * 10)
            .map_err(|e| format!("{e:?}"))?;
        let voice = advhd_audio::PcmVoice::new(clip, p.repeats).map_err(|e| format!("{e:?}"))?;
        self.sounds.insert(
            slot.to_vec(),
            FixtureSound {
                voice,
                associated_name: vec![],
                associated_context: 0,
                associated_value: 0.0,
            },
        );
        Ok(())
    }
}

impl advhd_vm::AudioStopHost for OpeningAudioFixture {
    type Error = String;
    fn decode_stop_pattern(&mut self, b: &[u8]) -> Result<Vec<u16>, String> {
        <Self as advhd_vm::BgmHost>::decode_slot(self, b)
    }
    fn stop_literal_matches(
        &mut self,
        p: &[u16],
        request: advhd_vm::AudioStop,
    ) -> Result<(), String> {
        let matches = |n: &[u16]| p.is_empty() || n.windows(p.len()).any(|s| s == p);
        // This fixture implements SE only. Reject a BGM match before mutation.
        if self
            .voice
            .as_ref()
            .is_some_and(|(slot, _, _)| matches(slot))
        {
            return Err("BGM fade ownership is not implemented by this fixture".into());
        }
        let names: Vec<_> = self.sounds.keys().filter(|n| matches(n)).cloned().collect();
        for name in names {
            let sound = self.sounds.remove(&name).unwrap();
            if let advhd_vm::AudioStop::Fade { ticks } = request {
                // Explicit relative tick origin and unity-volume CPU fixture.
                // No device acknowledgement or completed fade is invented.
                let fade = std::num::NonZeroU32::new(ticks)
                    .map(|d| advhd_audio::FadeOut::new(0, d, 1000).unwrap());
                self.detached_sounds.push((sound, fade));
            }
        }
        Ok(())
    }
}

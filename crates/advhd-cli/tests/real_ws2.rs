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
                        if config > 5 {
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
    println!("CONTROL scripts={scripts} flag_writes={writes} direct_jumps={jumps} flag_condition_steps={conditions} unsupported_condition_records={unsupported_conditions}");
}

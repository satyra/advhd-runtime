use crate::host::read_input;
use advhd_archive::WillV2Archive;
use advhd_script::Footer8Envelope;
use advhd_vm::{NativeProgram, RuntimeRequirement};
use std::{collections::BTreeMap, error::Error, io::Write, path::Path};

pub fn inspect(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let bytes = read_input(path)?;
    let archive = WillV2Archive::parse(&bytes)?;
    let mut totals = BTreeMap::<(u8, RuntimeRequirement), usize>::new();
    let mut scripts = 0;
    writeln!(output, "STATIC_RUNTIME_AUDIT profile=AdvHd19910Candidate reachability=not_analyzed nested_choices=parent_only execution_verified=false")?;
    for (entry_index, entry) in archive.entries().iter().enumerate() {
        if !entry.name().to_ascii_lowercase().ends_with(".ws2") {
            continue;
        }
        let envelope = Footer8Envelope::split_raw(entry.raw_payload())?;
        let body: Vec<_> = envelope
            .encoded_body
            .iter()
            .map(|b| b.rotate_right(2))
            .collect();
        let program = NativeProgram::decode(&body, 1_000_000).map_err(|error| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("entry={entry_index}: {error}"),
            )
        })?;
        let mut local = BTreeMap::<(u8, RuntimeRequirement), (usize, usize)>::new();
        for record in program.runtime_requirements() {
            let key = (record.opcode, record.requirement);
            let row = local.entry(key).or_insert((0, record.pc));
            row.0 += 1;
            *totals.entry(key).or_default() += 1;
        }
        for ((opcode, requirement), (count, first_pc)) in local {
            writeln!(output, "ENTRY index={entry_index} opcode=0x{opcode:02X} requirement={requirement:?} count={count} first_pc=0x{first_pc:X}")?;
        }
        scripts += 1;
    }
    writeln!(
        output,
        "SUMMARY scripts={scripts} instructions={}",
        totals.values().sum::<usize>()
    )?;
    for ((opcode, requirement), count) in totals {
        writeln!(
            output,
            "TOTAL opcode=0x{opcode:02X} requirement={requirement:?} count={count}"
        )?;
    }
    Ok(())
}

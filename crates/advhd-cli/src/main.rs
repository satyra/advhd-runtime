mod coverage;
mod host;
mod trace;

use std::{
    env,
    error::Error,
    ffi::OsStr,
    io::{self, BufWriter, Write},
    path::Path,
    process::ExitCode,
};

use advhd_archive::WillV2Archive;
use advhd_core::CandidateKind;
use advhd_image::Pna;
use advhd_script::{audit_native_direct_transfers, Decoder, Footer8Envelope, Profile};

use host::{read_input, scan_game_directory, MAX_DIRECTORY_ENTRIES, MAX_INPUT_BYTES};

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let command = arguments.next();
    let mut output = BufWriter::new(io::stdout().lock());
    if command.as_deref().and_then(OsStr::to_str) == Some("trace-archive-script") {
        return report(
            trace::command(arguments.collect(), &mut output).and_then(|()| {
                output.flush()?;
                Ok(())
            }),
            None,
        );
    }
    let (inspect, path): (Inspector, _) = match (
        command.as_deref().and_then(OsStr::to_str),
        arguments.next(),
        arguments.next(),
    ) {
        (Some("-h" | "--help"), None, None) => {
            return report(usage(&mut output).and_then(|()| output.flush()), None);
        }
        (Some("inspect-arc"), Some(path), None) => (inspect_arc, path),
        (Some("audit-archive-runtime"), Some(path), None) => (coverage::inspect, path),
        (Some("inspect-pna"), Some(path), None) => (inspect_pna, path),
        (Some("inspect-game"), Some(path), None) => (inspect_game, path),
        (Some("normalize-lua53-win32"), Some(path), None) => (normalize_lua53_win32, path),
        (Some("inspect-ws2-19-decoded"), Some(path), None) => (inspect_ws2_19_decoded, path),
        (Some("inspect-ws2-19910-raw"), Some(path), None) => (inspect_ws2_19910_raw, path),
        (Some("inspect-ws2-19910-flow-raw"), Some(path), None) => {
            (inspect_ws2_19910_flow_raw, path)
        }
        _ => {
            let _ = usage(&mut io::stderr().lock());
            return ExitCode::from(2);
        }
    };

    let path = Path::new(&path);
    let result = inspect(path, &mut output).and_then(|()| {
        output.flush()?;
        Ok(())
    });
    report(result, Some(path))
}

const MAX_FLOW_INSTRUCTIONS: usize = 1_000_000;

type Inspector = fn(&Path, &mut dyn Write) -> Result<(), Box<dyn Error>>;

fn report<E: std::fmt::Display>(result: Result<(), E>, path: Option<&Path>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            match path {
                Some(path) => eprintln!("{path:?}: {error}"),
                None => eprintln!("{error}"),
            }
            ExitCode::FAILURE
        }
    }
}

fn usage(output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "Usage: advhd-cli <inspect-arc|inspect-pna|inspect-game|inspect-ws2-19-decoded|inspect-ws2-19910-raw|inspect-ws2-19910-flow-raw|normalize-lua53-win32> <path>\n\
         trace-archive-script <archive> <entry-index> <flag-count> <number-count> <steps>  Explicit single-script diagnostic trace; zero-initialized variables\n\
         inspect-arc   WillV2 ARC index and raw payload ranges\n\
         audit-archive-runtime  Static runtime requirements for every WS2 record in one explicit archive; does not execute\n\
         inspect-pna   PNAP records and raw payload ranges\n\
         inspect-game  Resource extension candidates in the immediate directory\n\
         normalize-lua53-win32  Write the converted 64-bit Lua 5.3 binary chunk to stdout\n\
         inspect-ws2-19-decoded  Structural scan of already restored WS2 bytes (DarthFly 1.9 candidate)\n\
         inspect-ws2-19910-raw  Split raw footer and restore body (observed EXE candidate)\n\
         inspect-ws2-19910-flow-raw  Audit native candidate direct transfer targets without execution (max {MAX_FLOW_INSTRUCTIONS} instructions)\n\
         File size limit: {MAX_INPUT_BYTES} bytes. Directory entry limit: {MAX_DIRECTORY_ENTRIES}."
    )
}

fn normalize_lua53_win32(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let chunk = advhd_script::lua53::normalize_win32_chunk(&read_input(path)?)?;
    output.write_all(&chunk)?;
    Ok(())
}

fn inspect_ws2_19_decoded(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let bytes = read_input(path)?;
    let profile = Profile::DarthFly19Candidate;
    writeln!(
        output,
        "WS2 structural scan (input already restored; profile=DarthFly19Candidate)"
    )?;
    let mut decoder = Decoder::new(&bytes, profile);
    while let Some(instruction) = decoder.next_instruction()? {
        writeln!(
            output,
            "pc=0x{:X} next=0x{:X} opcode=0x{:02X} operands={}",
            instruction.pc,
            instruction.next_pc,
            instruction.opcode,
            instruction.operands.len(),
        )?;
    }
    Ok(())
}

fn inspect_ws2_19910_raw(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let (bytes, footer) = read_native_body(path)?;
    let body_len = bytes.len();
    writeln!(output, "WS2 structural scan profile=AdvHd19910Candidate body_bytes={body_len} raw_footer_words={footer:?}")?;
    let mut decoder = Decoder::new(&bytes, Profile::AdvHd19910Candidate);
    while let Some(instruction) = decoder.next_instruction()? {
        writeln!(
            output,
            "pc=0x{:X} next=0x{:X} opcode=0x{:02X} operands={}",
            instruction.pc,
            instruction.next_pc,
            instruction.opcode,
            instruction.operands.len()
        )?;
    }
    Ok(())
}

fn read_native_body(path: &Path) -> Result<(Vec<u8>, [u32; 2]), Box<dyn Error>> {
    let mut bytes = read_input(path)?;
    let envelope = Footer8Envelope::split_raw(&bytes)?;
    let body_len = envelope.encoded_body.len();
    let footer = envelope.footer_words_le();
    bytes.truncate(body_len);
    for byte in &mut bytes {
        *byte = byte.rotate_right(2);
    }
    Ok((bytes, footer))
}

fn inspect_ws2_19910_flow_raw(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let (body, footer) = read_native_body(path)?;
    let audit = audit_native_direct_transfers(&body, MAX_FLOW_INSTRUCTIONS)?;
    writeln!(output, "WS2 direct transfer audit profile=AdvHd19910Candidate body_bytes={} instructions={} transfers={} raw_footer_words={footer:?}", body.len(), audit.instruction_count, audit.transfers.len())?;
    for transfer in audit.transfers {
        writeln!(
            output,
            "source=0x{:X} opcode=0x{:02X} target=0x{:X} location={:?}",
            transfer.source_pc, transfer.opcode, transfer.target, transfer.location
        )?;
    }
    Ok(())
}

fn inspect_arc(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let bytes = read_input(path)?;
    let archive = WillV2Archive::parse(&bytes)?;
    writeln!(
        output,
        "WillV2 ARC index (structural match, raw payloads): {} entries, data at 0x{:X}",
        archive.entries().len(),
        archive.data_offset(),
    )?;
    for (index, entry) in archive.entries().iter().enumerate() {
        writeln!(
            output,
            "[{index}] offset=0x{:X} size={} name={:?}",
            entry.payload_offset(),
            entry.raw_payload().len(),
            entry.name(),
        )?;
    }
    Ok(())
}

fn inspect_pna(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let bytes = read_input(path)?;
    let pna = Pna::parse(&bytes)?;
    writeln!(
        output,
        "PNAP index (raw payloads): {} records, data at 0x{:X}, {} trailing bytes",
        pna.records().len(),
        pna.data_offset(),
        pna.trailing_bytes().len(),
    )?;
    writeln!(
        output,
        "unknown header bytes: {:02X?}",
        pna.unknown_header()
    )?;
    for (index, record) in pna.records().iter().enumerate() {
        writeln!(
            output,
            "[{index}] offset=0x{:X} size={} x={} y={} width={} height={}",
            record.payload_offset(),
            record.payload().len(),
            record.x(),
            record.y(),
            record.width(),
            record.height(),
        )?;
    }
    Ok(())
}

fn inspect_game(path: &Path, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let candidates = scan_game_directory(path, MAX_DIRECTORY_ENTRIES)?;
    writeln!(
        output,
        "{} resource candidates by extension (engine and version unverified)",
        candidates.len(),
    )?;
    for candidate in candidates {
        let kind = match candidate.kind {
            CandidateKind::Arc => "ARC",
            CandidateKind::Pna => "PNA",
            CandidateKind::Ws2 => "WS2",
        };
        writeln!(output, "{kind} {:?}", candidate.path)?;
    }
    Ok(())
}

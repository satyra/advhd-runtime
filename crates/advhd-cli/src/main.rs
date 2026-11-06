use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs::{self, File},
    io::{self, BufWriter, ErrorKind, Read, Write},
    path::Path,
    process::ExitCode,
};

use advhd_archive::WillV2Archive;
use advhd_core::{scan_game_directory, CandidateKind, MAX_DIRECTORY_ENTRIES};
use advhd_image::Pna;

const MAX_INPUT_BYTES: u64 = 256 * 1024 * 1024;

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let command = arguments.next();
    let mut output = BufWriter::new(io::stdout().lock());
    let (inspect, path): (Inspector, _) = match (
        command.as_deref().and_then(OsStr::to_str),
        arguments.next(),
        arguments.next(),
    ) {
        (Some("-h" | "--help"), None, None) => {
            return report(usage(&mut output).and_then(|()| output.flush()), None);
        }
        (Some("inspect-arc"), Some(path), None) => (inspect_arc, path),
        (Some("inspect-pna"), Some(path), None) => (inspect_pna, path),
        (Some("inspect-game"), Some(path), None) => (inspect_game, path),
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
        "Usage: advhd-cli <inspect-arc|inspect-pna|inspect-game> <path>\n\
         inspect-arc   WillV2 ARC index and raw payload ranges\n\
         inspect-pna   PNAP records and raw payload ranges\n\
         inspect-game  Resource extension candidates in the immediate directory\n\
         File size limit: {MAX_INPUT_BYTES} bytes. Directory entry limit: {MAX_DIRECTORY_ENTRIES}."
    )
}

fn read_input(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    if metadata.len() > MAX_INPUT_BYTES {
        return Err(input_too_large());
    }

    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(input_too_large());
    }
    Ok(bytes)
}

fn input_too_large() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("input exceeds {MAX_INPUT_BYTES} bytes"),
    )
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
    let candidates = scan_game_directory(path)?;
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

use std::{
    env, fmt,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use advhd_archive::WillV2Archive;
use advhd_image::Pna;

const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Default)]
struct Counts {
    bytes: u64,
    entries: usize,
    pnap: usize,
    records: usize,
    nonempty: usize,
    png_magic: usize,
    ogg_ext: usize,
    ws2_ext: usize,
    unknown_pna: usize,
    other: usize,
}

impl Counts {
    fn add(&mut self, archive: &Self) {
        self.bytes += archive.bytes;
        self.entries += archive.entries;
        self.pnap += archive.pnap;
        self.records += archive.records;
        self.nonempty += archive.nonempty;
        self.png_magic += archive.png_magic;
        self.ogg_ext += archive.ogg_ext;
        self.ws2_ext += archive.ws2_ext;
        self.unknown_pna += archive.unknown_pna;
        self.other += archive.other;
    }
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "bytes={} entries={} pnap={} records={} nonempty={} png_magic={} \
             ogg_ext={} ws2_ext={} unknown_pna={} other={}",
            self.bytes,
            self.entries,
            self.pnap,
            self.records,
            self.nonempty,
            self.png_magic,
            self.ogg_ext,
            self.ws2_ext,
            self.unknown_pna,
            self.other,
        )
    }
}

fn has_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

fn archive_paths(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if has_extension(&path, "arc") && entry.file_type()?.is_file() {
            paths.push(path);
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

fn check_archive_size(size: u64) -> io::Result<()> {
    if size > MAX_ARCHIVE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("archive exceeds {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    Ok(())
}

fn read_archive(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    check_archive_size(size)?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_ARCHIVE_BYTES + 1).read_to_end(&mut bytes)?;
    check_archive_size(bytes.len() as u64)?;
    Ok(bytes)
}

fn scan_archive(path: &Path) -> Counts {
    let name = path.file_name().expect("archive has a file name");
    let bytes = read_archive(path).unwrap_or_else(|error| panic!("{name:?}: {error}"));
    let archive = WillV2Archive::parse(&bytes).unwrap_or_else(|error| panic!("{name:?}: {error}"));
    let mut counts = Counts {
        bytes: bytes.len() as u64,
        entries: archive.entries().len(),
        ..Counts::default()
    };
    for (index, entry) in archive.entries().iter().enumerate() {
        let entry_path = Path::new(entry.name());
        let is_ogg = has_extension(entry_path, "ogg");
        let is_ws2 = has_extension(entry_path, "ws2");
        counts.ogg_ext += usize::from(is_ogg);
        counts.ws2_ext += usize::from(is_ws2);

        let payload = entry.raw_payload();
        if payload.starts_with(b"PNAP") {
            let pna = Pna::parse(payload).unwrap_or_else(|error| {
                panic!(
                    "{name:?}: entry #{index} at ARC offset 0x{:X}: {error}",
                    entry.payload_offset(),
                )
            });
            counts.pnap += 1;
            counts.records += pna.records().len();
            for record in pna.records() {
                counts.nonempty += usize::from(!record.payload().is_empty());
                counts.png_magic += usize::from(record.payload().starts_with(PNG_MAGIC));
            }
        } else if has_extension(entry_path, "pna") {
            counts.unknown_pna += 1;
            eprintln!(
                "{name:?}: entry #{index} at ARC offset 0x{:X}: unknown .pna payload (no PNAP magic)",
                entry.payload_offset(),
            );
        } else if !is_ogg && !is_ws2 {
            counts.other += 1;
        }
    }
    println!("ARC {name:?} {counts}");
    counts
}

#[test]
#[ignore = "requires an external game directory set in ADVHD_SAMPLE_DIR"]
fn check_real_sample() {
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let archives = archive_paths(&directory)
        .unwrap_or_else(|error| panic!("cannot list ADVHD_SAMPLE_DIR: {error}"));
    assert!(!archives.is_empty(), "ADVHD_SAMPLE_DIR has no ARC files");

    let mut total = Counts::default();
    for path in &archives {
        total.add(&scan_archive(path));
    }
    println!("TOTAL archives={} {total}", archives.len());
    assert_eq!(total.unknown_pna, 0, "unrecognized .pna payloads");
    assert!(total.pnap > 0, "no PNAP entries found");
}

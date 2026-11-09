use std::{
    env, fmt, fs,
    fs::OpenOptions,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use advhd_archive::WillV2Archive;
use advhd_image::{decode_embedded_png_rgba8, DecodedImage, Pna, PngDecodeLimits};

const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const SAMPLE_LIMITS: PngDecodeLimits = PngDecodeLimits {
    max_input_bytes: 64 * 1024 * 1024,
    max_output_bytes: 128 * 1024 * 1024,
    max_decoder_bytes: 128 * 1024 * 1024,
};

#[derive(Default)]
struct Counts {
    archives: usize,
    png_magic: usize,
    decoded: usize,
    trailing_images: usize,
    trailing_bytes: usize,
    direct: usize,
    pnap: usize,
    nonempty_pnap_payloads: usize,
    pna_dimension_mismatch: usize,
    exported_rgba: usize,
    exported_direct: bool,
    exported_pna: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "archives={} png_magic={} decoded={} trailing_images={} trailing_bytes={} direct={} pnap={} nonempty_pnap_payloads={} pna_dimension_mismatch={} exported_rgba={} exported_direct={} exported_pna={}",
            self.archives,
            self.png_magic,
            self.decoded,
            self.trailing_images,
            self.trailing_bytes,
            self.direct,
            self.pnap,
            self.nonempty_pnap_payloads,
            self.pna_dimension_mismatch,
            self.exported_rgba,
            self.exported_direct,
            self.exported_pna,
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

fn read_archive(path: &Path) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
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

fn json_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c.is_control() => output.push_str(&format!("\\u{:04x}", c as u32)),
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn export_rgba(
    directory: &Path,
    sample_number: usize,
    archive: &str,
    entry_index: usize,
    record_index: Option<usize>,
    image: &DecodedImage,
) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let rgba_filename = format!("sample-{sample_number:02}.rgba");
    let json_filename = format!("sample-{sample_number:02}.json");
    let mut rgba_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(&rgba_filename))?;
    rgba_file.write_all(image.rgba())?;
    let metadata = format!(
        "{{\n  \"archive\": {},\n  \"entry_index\": {entry_index},\n  \"record_index\": {},\n  \"width\": {},\n  \"height\": {},\n  \"rgba_filename\": {}\n}}\n",
        json_string(archive),
        record_index.map_or_else(|| "null".to_owned(), |index| index.to_string()),
        image.width(),
        image.height(),
        json_string(&rgba_filename),
    );
    let mut json_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(json_filename))?;
    json_file.write_all(metadata.as_bytes())
}

fn decode_or_panic(
    payload: &[u8],
    archive: &str,
    entry_index: usize,
    record_index: Option<usize>,
) -> (DecodedImage, usize) {
    decode_embedded_png_rgba8(payload, SAMPLE_LIMITS)
        .map(|(image, trailing)| (image, trailing.len()))
        .unwrap_or_else(|error| match record_index {
            Some(record_index) => {
                panic!("{archive:?}: entry #{entry_index}, PNAP record #{record_index}: {error}")
            }
            None => panic!("{archive:?}: entry #{entry_index}, direct PNG: {error}"),
        })
}

fn scan_archive(path: &Path, output: Option<&Path>, counts: &mut Counts) {
    let name = path.file_name().expect("archive has a file name");
    let name = name.to_string_lossy();
    let bytes = read_archive(path).unwrap_or_else(|error| panic!("{name:?}: {error}"));
    let archive = WillV2Archive::parse(&bytes).unwrap_or_else(|error| panic!("{name:?}: {error}"));
    for (entry_index, entry) in archive.entries().iter().enumerate() {
        let payload = entry.raw_payload();
        if payload.starts_with(b"PNAP") {
            counts.pnap += 1;
            let pna = Pna::parse(payload).unwrap_or_else(|error| {
                panic!(
                    "{name:?}: entry #{entry_index} at ARC offset 0x{:X}: {error}",
                    entry.payload_offset(),
                )
            });
            for (record_index, record) in pna.records().iter().enumerate() {
                if record.payload().is_empty() {
                    continue;
                }
                counts.nonempty_pnap_payloads += 1;
                counts.png_magic += usize::from(record.payload().starts_with(PNG_MAGIC));
                let (image, trailing) =
                    decode_or_panic(record.payload(), &name, entry_index, Some(record_index));
                counts.decoded += 1;
                counts.trailing_images += usize::from(trailing != 0);
                counts.trailing_bytes += trailing;
                counts.pna_dimension_mismatch += usize::from(
                    record.width() != image.width() || record.height() != image.height(),
                );
                if let Some(output) = output.filter(|_| counts.exported_pna < 2) {
                    export_rgba(
                        output,
                        counts.exported_pna + 101,
                        &name,
                        entry_index,
                        Some(record_index),
                        &image,
                    )
                    .unwrap_or_else(|error| {
                        panic!(
                            "cannot export RGBA sample from {name:?} entry #{entry_index}: {error}"
                        )
                    });
                    counts.exported_rgba += 1;
                    counts.exported_pna += 1;
                }
            }
        } else if payload.starts_with(PNG_MAGIC) {
            counts.png_magic += 1;
            let (image, trailing) = decode_or_panic(payload, &name, entry_index, None);
            counts.decoded += 1;
            counts.trailing_images += usize::from(trailing != 0);
            counts.trailing_bytes += trailing;
            counts.direct += 1;
            if let Some(output) = output.filter(|_| !counts.exported_direct) {
                export_rgba(output, 1, &name, entry_index, None, &image)
                    .unwrap_or_else(|error| {
                        panic!("cannot export direct RGBA sample from {name:?} entry #{entry_index}: {error}")
                    });
                counts.exported_rgba += 1;
                counts.exported_direct = true;
            }
        }
    }
    println!("ARC {name:?} cumulative {counts}");
}

fn prepare_output(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let canonical = path.canonicalize()?;
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let workspace = workspace.canonicalize()?;
    if canonical.starts_with(workspace) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ADVHD_PIXEL_OUTPUT_DIR must be outside the repository",
        ));
    }
    if fs::read_dir(&canonical)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "ADVHD_PIXEL_OUTPUT_DIR must be a new or empty directory",
        ));
    }
    Ok(())
}

#[test]
#[ignore = "requires game archives in ADVHD_SAMPLE_DIR"]
fn decode_real_png_pixels() {
    let directory = PathBuf::from(env::var_os("ADVHD_SAMPLE_DIR").expect("set ADVHD_SAMPLE_DIR"));
    let output = env::var_os("ADVHD_PIXEL_OUTPUT_DIR").map(PathBuf::from);
    if let Some(output) = output.as_deref() {
        prepare_output(output)
            .unwrap_or_else(|error| panic!("cannot use ADVHD_PIXEL_OUTPUT_DIR: {error}"));
    }
    let archives = archive_paths(&directory)
        .unwrap_or_else(|error| panic!("cannot list ADVHD_SAMPLE_DIR: {error}"));
    assert!(!archives.is_empty(), "ADVHD_SAMPLE_DIR has no ARC files");

    let mut counts = Counts {
        archives: archives.len(),
        ..Counts::default()
    };
    for path in &archives {
        scan_archive(path, output.as_deref(), &mut counts);
    }
    println!("TOTAL {counts}");
    assert!(counts.decoded > 0, "no PNG images decoded");
    assert!(counts.direct > 0, "no direct PNG entries decoded");
    assert!(
        counts.nonempty_pnap_payloads >= 2,
        "fewer than two nonempty PNAP payloads"
    );
    if output.is_some() {
        assert_eq!(
            counts.exported_rgba, 3,
            "expected one direct and two PNAP RGBA samples"
        );
        assert!(counts.exported_direct);
        assert_eq!(counts.exported_pna, 2);
    }
}

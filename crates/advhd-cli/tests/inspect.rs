use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "advhd-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_advhd-cli"))
}

fn inspect(command: &str, path: &Path) -> Output {
    cli().arg(command).arg(path).output().unwrap()
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn help_lists_read_only_commands_and_input_limits() {
    let output = stdout(cli().arg("--help").output().unwrap());
    assert!(output.contains("inspect-arc|inspect-pna|inspect-game"));
    assert!(output.contains("File size limit"));
    assert!(output.contains("Directory entry limit"));

    let invalid = cli().arg("inspect-arc").output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
}

#[test]
fn arc_command_lists_validated_raw_ranges() {
    let scratch = Scratch::new();
    let mut bytes = Vec::new();
    for value in [1_u32, 22, 1, 0] {
        bytes.extend(value.to_le_bytes());
    }
    for code_unit in "雪\n.ws2\0".encode_utf16() {
        bytes.extend(code_unit.to_le_bytes());
    }
    bytes.push(0x80);
    let path = scratch.file("sample.arc", &bytes);

    let output = stdout(inspect("inspect-arc", &path));
    assert!(output.contains("WillV2 ARC index"));
    assert!(output.contains("offset=0x1E size=1 name=\"雪\\n.ws2\""));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn pna_command_keeps_empty_records_and_signed_coordinates() {
    let scratch = Scratch::new();
    let mut bytes = [0; 0x14 + 0x28];
    bytes[..4].copy_from_slice(b"PNAP");
    bytes[0x10..0x14].copy_from_slice(&1_u32.to_le_bytes());
    bytes[0x1C..0x20].copy_from_slice(&(-7_i32).to_le_bytes());
    let path = scratch.file("sample.pna", &bytes);

    let output = stdout(inspect("inspect-pna", &path));
    assert!(output.contains("PNAP index"));
    assert!(output.contains("[0] offset=0x3C size=0 x=-7 y=0"));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn game_command_only_lists_immediate_extension_candidates() {
    let scratch = Scratch::new();
    scratch.file("a.ARC", b"not a real archive");
    scratch.file("b.pna", b"not a real PNAP");
    scratch.file("c.Ws2", b"not a real script");
    scratch.file("ignore.bin", b"");
    let subdirectory = scratch.0.join("nested.arc");
    fs::create_dir(&subdirectory).unwrap();
    fs::write(subdirectory.join("d.arc"), []).unwrap();

    let output = stdout(inspect("inspect-game", &scratch.0));
    assert!(output.contains("3 resource candidates by extension (engine and version unverified)"));
    assert!(output.find("a.ARC").unwrap() < output.find("b.pna").unwrap());
    assert!(output.find("b.pna").unwrap() < output.find("c.Ws2").unwrap());
    assert!(!output.contains("ignore.bin"));
    assert!(!output.contains("nested.arc"));
    assert!(!output.contains("d.arc"));
}

#[test]
fn malformed_inputs_fail_with_file_context_and_offset() {
    let scratch = Scratch::new();
    let path = scratch.file("broken.dat", &[0; 3]);

    for command in ["inspect-arc", "inspect-pna"] {
        let output = inspect(command, &path);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("broken.dat"));
        assert!(error.contains("at 0x"));
    }
}

#[test]
fn arc_command_rejects_input_one_byte_above_size_limit() {
    const CLI_SIZE_LIMIT: u64 = 256 * 1024 * 1024;

    let scratch = Scratch::new();
    let path = scratch.0.join("oversized.arc");
    fs::File::create(&path)
        .unwrap()
        .set_len(CLI_SIZE_LIMIT + 1)
        .unwrap();

    let output = inspect("inspect-arc", &path);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains(&format!("input exceeds {CLI_SIZE_LIMIT} bytes")));
}

#[test]
fn arc_command_rejects_a_directory_argument() {
    let scratch = Scratch::new();

    let output = inspect("inspect-arc", &scratch.0);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("expected a regular file"));
}

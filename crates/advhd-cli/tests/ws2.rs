use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "advhd-cli-ws2-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("restored.ws2");
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn inspect(path: &PathBuf) -> Output {
    Command::new(env!("CARGO_BIN_EXE_advhd-cli"))
        .arg("inspect-ws2-19-decoded")
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn command_reports_profile_and_record_offsets_without_operands() {
    let scratch = Scratch::new();
    const MARKER: &[u8] = b"NO_SCRIPT_TEXT_LEAK";
    let mut bytes = vec![0x04];
    bytes.extend(MARKER);
    bytes.extend([0, 0x05]);
    let path = scratch.file(&bytes);

    let output = inspect(&path);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("input already restored"));
    assert!(stdout.contains("profile=DarthFly19Candidate"));
    assert!(stdout.contains("pc=0x0 next=0x15 opcode=0x04 operands=20"));
    assert!(stdout.contains("pc=0x15 next=0x16 opcode=0x05 operands=0"));
    assert!(!stdout.contains(std::str::from_utf8(MARKER).unwrap()));
}

#[test]
fn unknown_opcode_fails_with_structural_diagnostic() {
    let scratch = Scratch::new();
    let path = scratch.file(&[0x14, b's', b'e', b'c', b'r', b'e', b't']);

    let output = inspect(&path);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("restored.ws2"));
    assert!(stderr.contains("WS2 at 0x0, opcode 0x14: unknown opcode"));
    assert!(!stderr.contains("secret"));
}

#[test]
fn truncated_fixed_operand_fails_with_structural_diagnostic() {
    let scratch = Scratch::new();
    let path = scratch.file(&[0xFF, 1, 2, 3, 4, 5, 6, 7]);

    let output = inspect(&path);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("WS2 at 0x0, opcode 0xFF: truncated field"));
}

fn inspect_native(bytes: &[u8]) -> Output {
    let scratch = Scratch::new();
    Command::new(env!("CARGO_BIN_EXE_advhd-cli"))
        .arg("inspect-ws2-19910-raw")
        .arg(scratch.file(bytes))
        .output()
        .unwrap()
}

#[test]
fn raw_command_restores_only_body_and_preserves_nonzero_footer() {
    let body = b"\x33secret\0target\0\x01\x01\x13\xFF";
    let mut raw: Vec<u8> = body.iter().map(|b| b.rotate_left(2)).collect();
    raw.extend([1, 0, 0, 0, 2, 0, 0, 0]);
    let output = inspect_native(&raw);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("profile=AdvHd19910Candidate body_bytes=19 raw_footer_words=[1, 2]"));
    assert!(stdout.contains("pc=0x0 next=0x11 opcode=0x33 operands=16"));
    assert!(stdout.contains("pc=0x12 next=0x13 opcode=0xFF operands=0"));
    assert!(!stdout.contains("secret"));
    assert!(!stdout.contains("target"));
}

#[test]
fn raw_command_rejects_missing_footer() {
    assert_eq!(inspect_native(&[0; 7]).status.code(), Some(1));
}

#[test]
fn raw_command_reports_unknown_without_profile_fallback() {
    let mut raw = vec![0x03u8.rotate_left(2)];
    raw.extend([0; 8]);
    let output = inspect_native(&raw);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("opcode 0x03: unknown opcode"));
}

#[test]
fn raw_choice_command_consumes_options_without_exposing_text() {
    let body = b"\x0F\x01\x01\0SECRET\0\0\0\0\x07target\0\xFF";
    let mut raw: Vec<u8> = body.iter().map(|b| b.rotate_left(2)).collect();
    raw.extend([0; 8]);
    let output = inspect_native(&raw);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("pc="))
            .count(),
        2
    );
    assert!(stdout.contains("pc=0x0 next=0x16 opcode=0x0F"));
    assert!(stdout.contains("pc=0x16 next=0x17 opcode=0xFF"));
    assert!(!stdout.contains("SECRET"));
    assert!(!stdout.contains("target"));
}

#[test]
fn raw_choice_command_reports_nested_opcode_location() {
    let body = b"\x0F\x01\x01\0SECRET\0\0\0\0\xE9";
    let mut raw: Vec<u8> = body.iter().map(|b| b.rotate_left(2)).collect();
    raw.extend([0; 8]);
    let output = inspect_native(&raw);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("opcode 0x0F: unknown nested opcode 0xE9 at 0xE"));
    assert!(!stderr.contains("SECRET"));
}

#[test]
fn flow_command_reports_targets_without_executing_them() {
    let scratch = Scratch::new();
    let body = [0x02u8, 0, 0, 0, 0, 0x06, 1, 0, 0, 0];
    let mut raw: Vec<u8> = body.iter().map(|b| b.rotate_left(2)).collect();
    raw.extend([0; 8]);
    let output = Command::new(env!("CARGO_BIN_EXE_advhd-cli"))
        .arg("inspect-ws2-19910-flow-raw")
        .arg(scratch.file(&raw))
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("instructions=2 transfers=2"));
    assert!(stdout.contains("source=0x0 opcode=0x02 target=0x0 location=InstructionStart"));
    assert!(stdout.contains("source=0x5 opcode=0x06 target=0x1 location=InsideInstruction"));
}

#[test]
fn flow_command_rejects_incomplete_scripts() {
    let scratch = Scratch::new();
    let mut raw = vec![0x02u8.rotate_left(2)];
    raw.extend([0; 8]);
    let output = Command::new(env!("CARGO_BIN_EXE_advhd-cli"))
        .arg("inspect-ws2-19910-flow-raw")
        .arg(scratch.file(&raw))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("truncated field"));
}

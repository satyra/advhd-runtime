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

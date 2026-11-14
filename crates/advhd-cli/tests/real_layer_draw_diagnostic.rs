//! Constructed rejection cases using the licensed graphics and mask archives.
use advhd_archive::WillV2Archive;
use advhd_probe::{OpeningFiles, ProbeScope};
use advhd_script::Footer8Envelope;
use std::{fs, panic::AssertUnwindSafe, path::PathBuf};

struct ArchiveFixture(PathBuf);

impl Drop for ArchiveFixture {
    fn drop(&mut self) {
        fs::remove_file(self.0.join("AdvHD.cmv")).unwrap();
        fs::remove_dir(&self.0).unwrap();
    }
}

fn encode_script(body: &[u8]) -> Vec<u8> {
    body.iter()
        .map(|byte| byte.rotate_left(2))
        .chain([0; 8])
        .collect()
}

fn fixture(draw: &[u8], id: u8) -> (OpeningFiles, ArchiveFixture) {
    let mut files = OpeningFiles::from_env();
    let bytes = fs::read(&files.opening).unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entries = archive.entries();
    let mut index = Vec::new();
    let mut payload = Vec::new();
    let mut append = |name: &str, body: &[u8]| {
        index.extend((body.len() as u32).to_le_bytes());
        index.extend((payload.len() as u32).to_le_bytes());
        for unit in name.encode_utf16().chain([0]) {
            index.extend(unit.to_le_bytes());
        }
        payload.extend_from_slice(body);
    };
    for entry in entries {
        if entry.name().eq_ignore_ascii_case(&files.entry) {
            let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
            let mut body: Vec<_> = envelope
                .encoded_body
                .iter()
                .map(|byte| byte.rotate_right(2))
                .collect();
            let transfer = b"\x07DRAW_AUDIT\0";
            body[2281..3301].fill(0);
            body[2281..2281 + transfer.len()].copy_from_slice(transfer);
            append(entry.name(), &encode_script(&body));
        } else {
            append(entry.name(), entry.raw_payload());
        }
    }
    let mut test_body = draw.to_vec();
    test_body.extend_from_slice(b"\x14\0\0\0\0char\0Draw audit%K%P\0\0\xff");
    append("DRAW_AUDIT.ws2", &encode_script(&test_body));
    let mut patched = ((entries.len() + 1) as u32).to_le_bytes().to_vec();
    patched.extend((index.len() as u32).to_le_bytes());
    patched.extend(index);
    patched.extend(payload);

    let fixture = ArchiveFixture(std::env::temp_dir().join(format!(
        "advhd-layer-draw-diagnostic-{}-{id}",
        std::process::id()
    )));
    fs::create_dir(&fixture.0).unwrap();
    files.opening = fixture.0.join("AdvHD.cmv");
    fs::write(&files.opening, patched).unwrap();
    (files, fixture)
}

#[test]
#[ignore = "requires licensed original archives"]
fn additive_draw_reports_the_instruction_that_introduced_the_unverified_combination() {
    let additive_load = b"\x33audit\0WHITE.PNG\0\x01\x06";
    let mask = b"\x40audit\0LAYERMASK_1037.PNG\0\0".as_slice();
    let effect = b"\x42audit\0\x01\0".as_slice();
    let clear_effects = b"\x43audit\0".as_slice();
    for (id, before, cause, after) in [
        (1, [].as_slice(), mask, [].as_slice()),
        (2, [].as_slice(), effect, [].as_slice()),
        (3, effect, mask, clear_effects),
        (4, mask, mask, [].as_slice()),
    ] {
        let draw = [additive_load.as_slice(), before, cause, after].concat();
        let (files, _fixture) = fixture(&draw, id);
        let scope = ProbeScope {
            delegate_audio_playback: true,
            retain_history_checkpoints: false,
            transferred_text_limit: Some(1000),
            ..ProbeScope::through_composited_transitions()
        };
        let error = std::panic::catch_unwind(AssertUnwindSafe(|| {
            advhd_probe::run_opening_scene_probe_with_lazy_frames(
                &files,
                scope,
                |text, _, _, render| {
                    if String::from_utf16(&text.script).unwrap() == "DRAW_AUDIT" {
                        render();
                    }
                    true
                },
                |_| {},
                |_| true,
            )
        }))
        .expect_err("unverified additive composition was accepted");
        let message = error.downcast_ref::<String>().unwrap();
        assert!(
            message.contains("additive draw with a mask or postprocessing"),
            "{message}"
        );
        assert!(message.contains("script=DRAW_AUDIT"), "{message}");
        assert!(
            message.contains(&format!("PC=0x{:X}", additive_load.len() + before.len())),
            "{message}"
        );
        assert!(
            message.contains(&format!("opcode=0x{:02X}", cause[0])),
            "{message}"
        );
        assert!(
            message.contains(&format!("operands={:02X?}", &cause[1..])),
            "{message}"
        );
        assert!(message.contains("layer=\"audit\" option=6"), "{message}");
    }
}

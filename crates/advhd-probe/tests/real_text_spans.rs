use advhd_archive::WillV2Archive;
use advhd_script::{native_text::TextParameters, Decoder, Footer8Envelope, Profile};
use advhd_vm::TextMarkup;

#[test]
#[ignore = "requires licensed AdvHD.cmv in ADVHD_ARCHIVE_PATH"]
fn original_line_582_uses_21_point_font_and_keeps_its_wait() {
    let bytes =
        std::fs::read(std::env::var_os("ADVHD_ARCHIVE_PATH").expect("set ADVHD_ARCHIVE_PATH"))
            .unwrap();
    let archive = WillV2Archive::parse(&bytes).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name().eq_ignore_ascii_case("CO_01.WS2"))
        .unwrap();
    let envelope = Footer8Envelope::split_raw(entry.raw_payload()).unwrap();
    let body: Vec<_> = envelope
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    while let Some(instruction) = decoder.next_instruction().unwrap() {
        if instruction.pc != 0x2174a {
            continue;
        }
        assert_eq!(instruction.opcode, 0x14);
        let parameters = TextParameters::parse(instruction.operands).unwrap();
        assert_eq!(parameters.line_id, 582);
        assert_eq!(parameters.voice_slot, b"char");
        assert_eq!(parameters.flag, 0);
        let decoded = encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(parameters.text)
            .unwrap();
        let markup = TextMarkup::parse(&decoded.encode_utf16().collect::<Vec<_>>()).unwrap();
        assert!(markup.input_wait && markup.page_marker);
        assert_eq!(markup.x_spans.len(), 1);
        let span = &markup.x_spans[0];
        assert_eq!(span.range, 0..markup.text.len());
        assert_eq!(
            (span.value, span.logical_font_height(), span.font_weight()),
            (21, 28, 400)
        );
        println!(
            "CO_01 pc={} next={} line={} span={:?}",
            instruction.pc, instruction.next_pc, parameters.line_id, span
        );
        return;
    }
    panic!("original text instruction not found");
}

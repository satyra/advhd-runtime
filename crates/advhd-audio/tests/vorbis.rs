use advhd_audio::{DecodeError, PcmClip};

#[test]
fn missing_stream_is_not_a_silent_clip() {
    assert!(PcmClip::decode_vorbis(&[], 100).is_err());
    assert!(PcmClip::decode_vorbis(b"OggS", 100).is_err());
}

#[test]
fn independently_encoded_synthetic_clip_and_container_failures() {
    let bytes = include_bytes!("../../../tests/fixtures/audio/synthetic-stereo.ogg");
    let reference = include_bytes!("../../../tests/fixtures/audio/synthetic-stereo.pcm");
    let pcm = PcmClip::decode_vorbis(bytes, 1024).unwrap();
    assert_eq!(advhd_audio::vorbis_channels(bytes).unwrap(), pcm.channels());
    assert_eq!(
        (pcm.frames(), pcm.sample_rate(), pcm.channels()),
        (1024, 44100, 2)
    );
    let (reference, rest) = reference.as_chunks::<2>();
    assert!(rest.is_empty());
    assert_eq!(reference.len(), pcm.samples().len());
    for (a, &b) in reference.iter().zip(pcm.samples()) {
        assert!((i32::from(i16::from_le_bytes(*a)) - i32::from(b)).abs() <= 2);
    }
    for len in 0..bytes.len() {
        assert!(
            PcmClip::decode_vorbis(&bytes[..len], 1024).is_err(),
            "accepted prefix {len}"
        );
    }
    let mut bad = bytes.to_vec();
    bad[40] ^= 1;
    assert!(matches!(
        PcmClip::decode_vorbis(&bad, 1024),
        Err(DecodeError::Ogg(_))
    ));
    let chained = [bytes.as_slice(), bytes.as_slice()].concat();
    assert!(matches!(
        PcmClip::decode_vorbis(&chained, 2048),
        Err(DecodeError::ChainedStream | DecodeError::Ogg(_))
    ));
    assert!(matches!(
        PcmClip::decode_vorbis(bytes, 1023),
        Err(DecodeError::FrameLimit { .. })
    ));
}

#[test]
fn device_header_requires_a_vorbis_identification_packet_and_supported_channels() {
    fn container(packet: Vec<u8>) -> Vec<u8> {
        let mut result = Vec::new();
        ogg::writing::PacketWriter::new(&mut result)
            .write_packet(
                packet.into_boxed_slice(),
                1,
                ogg::writing::PacketWriteEndInfo::EndStream,
                0,
            )
            .unwrap();
        result
    }
    for channels in [1, 2, 6] {
        let mut packet = vec![0; 30];
        packet[..7].copy_from_slice(b"\x01vorbis");
        packet[11] = channels;
        let result = advhd_audio::vorbis_channels(&container(packet));
        if channels == 6 {
            assert!(matches!(result, Err(DecodeError::UnsupportedChannels(6))));
        } else {
            assert_eq!(result.unwrap(), channels);
        }
    }
    assert!(advhd_audio::vorbis_channels(&container(b"\x01vorbis".to_vec())).is_err());
    assert!(advhd_audio::vorbis_channels(&container(vec![0; 30])).is_err());
    assert!(advhd_audio::vorbis_channels(b"OggS").is_err());
}

#[test]
#[ignore = "requires external original OGG and independent libsndfile PCM reference"]
fn real_vorbis_matches_independent_decoder() {
    let root =
        std::path::PathBuf::from(std::env::var_os("ADVHD_AUDIO_SAMPLE_DIR").expect("sample dir"));
    for (name, frames) in [("BGM09", 4_874_210), ("SE_15A_011", 10_848)] {
        let bytes = std::fs::read(root.join(format!("{name}.OGG"))).unwrap();
        let reference = std::fs::read(root.join(format!("{name}.reference.pcm"))).unwrap();
        let pcm = PcmClip::decode_vorbis(&bytes, frames).unwrap();
        assert_eq!(pcm.sample_rate(), 44_100);
        assert_eq!(pcm.channels(), 2);
        assert_eq!(pcm.frames(), frames);
        assert_eq!(reference.len(), pcm.samples().len() * 2);
        let (reference, remainder) = reference.as_chunks::<2>();
        assert!(remainder.is_empty());
        let maximum_error = reference
            .iter()
            .zip(pcm.samples())
            .map(|(a, &b)| (i32::from(i16::from_le_bytes(*a)) - i32::from(b)).abs())
            .max()
            .unwrap();
        assert!(maximum_error <= 2, "{name}: max PCM error {maximum_error}");
        assert!(pcm.samples().iter().any(|&v| v != 0));
        assert!(matches!(
            PcmClip::decode_vorbis(&bytes, 1),
            Err(DecodeError::FrameLimit { .. })
        ));
        assert!(PcmClip::decode_vorbis(&bytes[..bytes.len() - 1], frames).is_err());
        println!("AUDIO_DECODE resource={name} frames={frames} rate=44100 channels=2 max_pcm_error={maximum_error} device_output=false ws2_executed=false");
    }
}

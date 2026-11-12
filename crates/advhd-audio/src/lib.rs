//! Platform-independent audio decoding. No device, filesystem or WS2 execution.
use lewton::{inside_ogg::OggStreamReader, VorbisError};
use std::io::Cursor;
mod fade;
mod start_envelope;
mod voice;
pub use fade::{FadeError, FadeOut, FadeTick};
pub use start_envelope::{StartEnvelope, StartEnvelopeError, StartEnvelopeTick};
pub use voice::{PcmVoice, VoiceError};

/// Read only the Vorbis identification packet when a device owns decoding.
pub fn vorbis_channels(bytes: &[u8]) -> Result<u8, DecodeError> {
    let mut packets = ogg::PacketReader::new(Cursor::new(bytes));
    let packet = packets
        .read_packet()
        .map_err(DecodeError::Ogg)?
        .ok_or(DecodeError::IncompleteStream)?;
    if packet.data.len() < 30 || &packet.data[..7] != b"\x01vorbis" {
        return Err(DecodeError::IncompleteStream);
    }
    match packet.data[11] {
        n @ (1 | 2) => Ok(n),
        n => Err(DecodeError::UnsupportedChannels(n)),
    }
}

#[derive(Debug)]
pub enum DecodeError {
    Vorbis(VorbisError),
    Ogg(ogg::OggReadError),
    IncompleteStream,
    InvalidGranuleLength,
    UnsupportedChannels(u8),
    ChainedStream,
    FrameLimit { limit: usize },
}

#[derive(Debug, Clone)]
pub struct PcmClip {
    sample_rate: u32,
    channels: u8,
    samples: Vec<i16>,
    comments: Vec<(String, String)>,
}

impl PcmClip {
    /// Decode one mono/stereo logical Vorbis stream, with an explicit PCM bound.
    /// This does not interpret engine loop metadata or produce device output.
    pub fn decode_vorbis(bytes: &[u8], max_frames: usize) -> Result<Self, DecodeError> {
        // Lewton may treat EOF without EOS as a normal end. Require a complete
        // single logical stream before accepting a resident game clip.
        let mut packets = ogg::PacketReader::new(Cursor::new(bytes));
        let first = packets
            .read_packet()
            .map_err(DecodeError::Ogg)?
            .ok_or(DecodeError::IncompleteStream)?;
        if !first.first_in_stream() {
            return Err(DecodeError::IncompleteStream);
        }
        let serial = first.stream_serial();
        let mut ended = first.last_in_stream();
        let mut final_granule = first.absgp_page();
        while let Some(packet) = packets.read_packet().map_err(DecodeError::Ogg)? {
            if ended || packet.first_in_stream() || packet.stream_serial() != serial {
                return Err(DecodeError::ChainedStream);
            }
            ended = packet.last_in_stream();
            final_granule = packet.absgp_page();
        }
        if !ended {
            return Err(DecodeError::IncompleteStream);
        }
        if final_granule > max_frames as u64 {
            return Err(DecodeError::FrameLimit { limit: max_frames });
        }
        let expected_frames = final_granule as usize;
        let mut decoder = OggStreamReader::new(Cursor::new(bytes)).map_err(DecodeError::Vorbis)?;
        let channels = decoder.ident_hdr.audio_channels;
        if !matches!(channels, 1 | 2) {
            return Err(DecodeError::UnsupportedChannels(channels));
        }
        let sample_rate = decoder.ident_hdr.audio_sample_rate;
        let serial = decoder.stream_serial();
        let mut samples = Vec::new();
        while let Some(mut packet) = decoder.read_dec_packet_itl().map_err(DecodeError::Vorbis)? {
            if decoder.stream_serial() != serial {
                return Err(DecodeError::ChainedStream);
            }
            // EOS granule is authoritative for this zero-origin resident clip.
            // Lewton's page-relative accounting can retain trailing padding.
            let remaining = expected_frames - samples.len() / channels as usize;
            if packet.len() / channels as usize > remaining {
                packet.truncate(remaining * channels as usize);
            }
            samples.extend(packet);
        }
        if samples.len() / channels as usize != expected_frames {
            return Err(DecodeError::InvalidGranuleLength);
        }
        Ok(Self {
            sample_rate,
            channels,
            samples,
            comments: decoder.comment_hdr.comment_list,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn channels(&self) -> u8 {
        self.channels
    }
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels as usize
    }
    pub fn comments(&self) -> &[(String, String)] {
        &self.comments
    }
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }
}

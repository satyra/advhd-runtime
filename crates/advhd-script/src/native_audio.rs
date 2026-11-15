//! Observed 1.9.9.10 audio operands, not device playback semantics.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioParameterError {
    MissingTerminator,
    InvalidTailLength,
}

fn string(bytes: &[u8]) -> Result<(&[u8], &[u8]), AudioParameterError> {
    let end = bytes
        .iter()
        .position(|&b| b == 0)
        .ok_or(AudioParameterError::MissingTerminator)?;
    Ok((&bytes[..end], &bytes[end + 1..]))
}

/// Names are still encoded script bytes. No UTF-8 or path policy is assumed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BgmParameters<'a> {
    pub slot: &'a [u8],
    pub resource: &'a [u8],
    pub first_seconds: f32,
    pub second_seconds: f32,
    pub control_i16: i16,
    pub level: i16,
    pub control_u8: u8,
    pub control_u32: u32,
}

impl<'a> BgmParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AudioParameterError> {
        let (slot, rest) = string(bytes)?;
        let (resource, tail) = string(rest)?;
        if tail.len() != 17 {
            return Err(AudioParameterError::InvalidTailLength);
        }
        Ok(Self {
            slot,
            resource,
            first_seconds: f32::from_le_bytes(tail[..4].try_into().unwrap()),
            second_seconds: f32::from_le_bytes(tail[4..8].try_into().unwrap()),
            control_i16: i16::from_le_bytes(tail[8..10].try_into().unwrap()),
            level: i16::from_le_bytes(tail[10..12].try_into().unwrap()),
            control_u8: tail[12],
            control_u32: u32::from_le_bytes(tail[13..17].try_into().unwrap()),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundParameters<'a> {
    pub slot: &'a [u8],
    pub resource: &'a [u8],
    pub first_seconds: f32,
    pub second_seconds: f32,
    pub control_i16: i16,
    pub level: i16,
    pub boolean_byte: u8,
    pub control_a: i16,
    pub control_b: i16,
    pub control_u8: u8,
    pub control_u32: u32,
}

impl<'a> SoundParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AudioParameterError> {
        let (slot, rest) = string(bytes)?;
        let (resource, tail) = string(rest)?;
        if tail.len() != 22 {
            return Err(AudioParameterError::InvalidTailLength);
        }
        Ok(Self {
            slot,
            resource,
            first_seconds: f32::from_le_bytes(tail[..4].try_into().unwrap()),
            second_seconds: f32::from_le_bytes(tail[4..8].try_into().unwrap()),
            control_i16: i16::from_le_bytes(tail[8..10].try_into().unwrap()),
            level: i16::from_le_bytes(tail[10..12].try_into().unwrap()),
            boolean_byte: tail[12],
            control_a: i16::from_le_bytes(tail[13..15].try_into().unwrap()),
            control_b: i16::from_le_bytes(tail[15..17].try_into().unwrap()),
            control_u8: tail[17],
            control_u32: u32::from_le_bytes(tail[18..22].try_into().unwrap()),
        })
    }
}

/// 29: one encoded slot pattern and one f32 duration in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioStopParameters<'a> {
    pub pattern: &'a [u8],
    pub seconds: f32,
}
impl<'a> AudioStopParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AudioParameterError> {
        let (pattern, tail) = string(bytes)?;
        if tail.len() != 4 {
            return Err(AudioParameterError::InvalidTailLength);
        }
        Ok(Self {
            pattern,
            seconds: f32::from_le_bytes(tail.try_into().unwrap()),
        })
    }
}

/// 20/2A: an encoded slot name, f32 duration in seconds and signed i16 level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioVolumeParameters<'a> {
    pub slot: &'a [u8],
    pub seconds: f32,
    pub level: i16,
}

impl<'a> AudioVolumeParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AudioParameterError> {
        let (slot, tail) = string(bytes)?;
        if tail.len() != 6 {
            return Err(AudioParameterError::InvalidTailLength);
        }
        Ok(Self {
            slot,
            seconds: f32::from_le_bytes(tail[..4].try_into().unwrap()),
            level: i16::from_le_bytes(tail[4..].try_into().unwrap()),
        })
    }
}

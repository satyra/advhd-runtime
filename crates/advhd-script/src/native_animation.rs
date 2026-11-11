//! Parameter decoding and observed scalar-channel routing, not animation execution.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationParameterError {
    MissingTerminator,
    InvalidTailLength,
    UnsupportedGroup(u16),
}

fn string(bytes: &[u8]) -> Result<(&[u8], &[u8]), AnimationParameterError> {
    let end = bytes
        .iter()
        .position(|&b| b == 0)
        .ok_or(AnimationParameterError::MissingTerminator)?;
    Ok((&bytes[..end], &bytes[end + 1..]))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationParameters<'a> {
    pub layer_name: &'a [u8],
    pub animation_name: &'a [u8],
    pub group: u16,
    pub curve: u8,
    pub indirect_mask: u8,
    pub values: [f32; 4],
    pub duration_seconds: f32,
    pub repeat: i16,
    pub delay_seconds: f32,
}

impl<'a> AnimationParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AnimationParameterError> {
        let (layer_name, rest) = string(bytes)?;
        Self::parse_named(layer_name, rest)
    }

    pub fn parse_scene(bytes: &'a [u8]) -> Result<Self, AnimationParameterError> {
        Self::parse_named(&[], bytes)
    }

    fn parse_named(layer_name: &'a [u8], rest: &'a [u8]) -> Result<Self, AnimationParameterError> {
        let (animation_name, tail) = string(rest)?;
        if tail.len() != 30 {
            return Err(AnimationParameterError::InvalidTailLength);
        }
        let float = |start| f32::from_le_bytes(tail[start..start + 4].try_into().unwrap());
        Ok(Self {
            layer_name,
            animation_name,
            group: u16::from_le_bytes(tail[..2].try_into().unwrap()),
            curve: tail[2],
            indirect_mask: tail[3],
            values: [float(4), float(8), float(12), float(16)],
            duration_seconds: float(20),
            repeat: i16::from_le_bytes(tail[24..26].try_into().unwrap()),
            delay_seconds: float(26),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationWaitParameters<'a> {
    pub layer_name: &'a [u8],
    pub animation_name: &'a [u8],
    pub repeat_override: i16,
    pub wait_mode: u8,
    /// Preserve the byte; the native call normalizes it with != 0.
    pub flag: u8,
    pub callback: &'a [u8],
}

impl<'a> AnimationWaitParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, AnimationParameterError> {
        let (layer_name, rest) = string(bytes)?;
        Self::parse_named(layer_name, rest)
    }

    pub fn parse_scene(bytes: &'a [u8]) -> Result<Self, AnimationParameterError> {
        Self::parse_named(&[], bytes)
    }

    fn parse_named(layer_name: &'a [u8], rest: &'a [u8]) -> Result<Self, AnimationParameterError> {
        let (animation_name, tail) = string(rest)?;
        if tail.len() < 5 {
            return Err(AnimationParameterError::InvalidTailLength);
        }
        let (callback, trailing) = string(&tail[4..])?;
        if !trailing.is_empty() {
            return Err(AnimationParameterError::InvalidTailLength);
        }
        Ok(Self {
            layer_name,
            animation_name,
            repeat_override: i16::from_le_bytes(tail[..2].try_into().unwrap()),
            wait_mode: tail[2],
            flag: tail[3],
            callback,
        })
    }
}

/// Pairs of (native scalar channel, source value index), in native call order.
/// This is not the property numbering used by 0x45/0x46.
pub fn animation_channels(group: u16) -> Result<&'static [(u8, usize)], AnimationParameterError> {
    Ok(match group {
        0 => &[(0, 3)],
        1 => &[(1, 0), (2, 1)],
        2 => &[(3, 0), (4, 1)],
        3 => &[(5, 2), (6, 1), (7, 0)],
        4 => &[(8, 0), (9, 1)],
        5 => &[(10, 0), (11, 1), (12, 2), (13, 3)],
        6 => &[(14, 0), (15, 1)],
        7 => &[(16, 0), (17, 1), (18, 2)],
        8 => &[(19, 0), (20, 1)],
        9 => &[(21, 0)],
        10 => &[(22, 0), (23, 1)],
        _ => return Err(AnimationParameterError::UnsupportedGroup(group)),
    })
}

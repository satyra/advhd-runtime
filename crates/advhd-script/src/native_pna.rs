//! Observed native 1.9.9.10 PNA animation key operands (0x51).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PnaKeyParameters<'a> {
    pub layer: &'a [u8],
    pub animation: &'a [u8],
    pub frame: i16,
    pub fraction: f32,
    pub flag: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PnaParameterError {
    MissingLayerTerminator,
    MissingAnimationTerminator,
    TrailingLength(usize),
}
impl<'a> PnaKeyParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, PnaParameterError> {
        let first = bytes
            .iter()
            .position(|&b| b == 0)
            .ok_or(PnaParameterError::MissingLayerTerminator)?;
        let rest = &bytes[first + 1..];
        let second = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(PnaParameterError::MissingAnimationTerminator)?;
        let tail = &rest[second + 1..];
        if tail.len() != 7 {
            return Err(PnaParameterError::TrailingLength(tail.len()));
        }
        Ok(Self {
            layer: &bytes[..first],
            animation: &rest[..second],
            frame: i16::from_le_bytes(tail[..2].try_into().unwrap()),
            fraction: f32::from_le_bytes(tail[2..6].try_into().unwrap()),
            flag: tail[6] != 0,
        })
    }
}

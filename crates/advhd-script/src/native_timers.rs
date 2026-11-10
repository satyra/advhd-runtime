//! Candidate 1.9.9.10 layouts: 11 = name, u8 config, f32 duration;
//! 12 = name, u8 mode, callback name. Names remain original encoded bytes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerParameterError {
    MissingNameTerminator,
    InvalidCreateTail { actual: usize },
    MissingMode,
    MissingCallbackTerminator,
    TrailingBytes,
}

fn name_and_tail(bytes: &[u8]) -> Result<(&[u8], &[u8]), TimerParameterError> {
    let end = bytes
        .iter()
        .position(|&b| b == 0)
        .ok_or(TimerParameterError::MissingNameTerminator)?;
    Ok((&bytes[..end], &bytes[end + 1..]))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimerCreateParameters<'a> {
    pub name: &'a [u8],
    pub config: u8,
    pub duration: f32,
}

impl<'a> TimerCreateParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, TimerParameterError> {
        let (name, tail) = name_and_tail(operands)?;
        if tail.len() != 5 {
            return Err(TimerParameterError::InvalidCreateTail { actual: tail.len() });
        }
        Ok(Self {
            name,
            config: tail[0],
            duration: f32::from_le_bytes(tail[1..].try_into().unwrap()),
        })
    }

    /// The native signed-byte test uses only the high bit (4572D9).
    pub fn duration_is_indirect(&self) -> bool {
        self.config & 0x80 != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerWaitParameters<'a> {
    pub name: &'a [u8],
    pub mode: u8,
    pub callback: &'a [u8],
}

impl<'a> TimerWaitParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, TimerParameterError> {
        let (name, tail) = name_and_tail(operands)?;
        let (&mode, callback) = tail.split_first().ok_or(TimerParameterError::MissingMode)?;
        let end = callback
            .iter()
            .position(|&b| b == 0)
            .ok_or(TimerParameterError::MissingCallbackTerminator)?;
        if end + 1 != callback.len() {
            return Err(TimerParameterError::TrailingBytes);
        }
        Ok(Self {
            name,
            mode,
            callback: &callback[..end],
        })
    }
}

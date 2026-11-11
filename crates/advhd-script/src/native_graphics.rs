//! Candidate 1.9.9.10 opcode 33 parameter decoding, not layer execution.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicsLoadParameters<'a> {
    /// Original bytes, excluding NUL. Decoding/variable substitution belongs to
    /// the host's verified string conversion, not a UTF-8 assumption here.
    pub layer_name: &'a [u8],
    pub resource_name: &'a [u8],
    /// First trailing byte is normalized with `!= 0` by 0x45BAF8.
    /// Its renderer meaning is not yet established.
    pub option_flag: bool,
    /// Second trailing byte is passed as an unsigned value without normalization.
    pub option_value: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsParameterError {
    MissingLayerTerminator,
    MissingResourceTerminator,
    InvalidTrailingLength { actual: usize },
}

impl<'a> GraphicsLoadParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, GraphicsParameterError> {
        let first = operands
            .iter()
            .position(|&b| b == 0)
            .ok_or(GraphicsParameterError::MissingLayerTerminator)?;
        let remaining = &operands[first + 1..];
        let second = remaining
            .iter()
            .position(|&b| b == 0)
            .ok_or(GraphicsParameterError::MissingResourceTerminator)?;
        let tail = &remaining[second + 1..];
        if tail.len() != 2 {
            return Err(GraphicsParameterError::InvalidTrailingLength { actual: tail.len() });
        }
        Ok(Self {
            layer_name: &operands[..first],
            resource_name: &remaining[..second],
            option_flag: tail[0] != 0,
            option_value: tail[1],
        })
    }
}

/// Native opcode 40 selects one of the layer's two mask texture slots.
pub struct LayerMaskParameters<'a> {
    pub layer: &'a [u8],
    pub resource: &'a [u8],
    pub slot: u8,
}

impl<'a> LayerMaskParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, GraphicsParameterError> {
        let first = operands
            .iter()
            .position(|&b| b == 0)
            .ok_or(GraphicsParameterError::MissingLayerTerminator)?;
        let rest = &operands[first + 1..];
        let second = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(GraphicsParameterError::MissingResourceTerminator)?;
        let tail = &rest[second + 1..];
        let &[slot] = tail else {
            return Err(GraphicsParameterError::InvalidTrailingLength { actual: tail.len() });
        };
        Ok(Self {
            layer: &operands[..first],
            resource: &rest[..second],
            slot,
        })
    }
}

/// Observed caller branches after 0x4960D0, not a renderer implementation.
/// Zero reports failure; negative reuse leaves events alone; positive creation
/// calls exact-name event cancellation before proceeding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsCreationEffect {
    Failed,
    PreserveEvents,
    CancelLayerEvents,
}

pub fn graphics_creation_effect(native_result: i32) -> GraphicsCreationEffect {
    match native_result.cmp(&0) {
        std::cmp::Ordering::Equal => GraphicsCreationEffect::Failed,
        std::cmp::Ordering::Less => GraphicsCreationEffect::PreserveEvents,
        std::cmp::Ordering::Greater => GraphicsCreationEffect::CancelLayerEvents,
    }
}

/// Opcode 39 selects signed record positions in a type-2 PNA layer.
pub struct CharacterPartParameters<'a> {
    pub layer_name: &'a [u8],
    pub mode: u8,
    pub visible: u8,
    indices: &'a [u8],
}

impl<'a> CharacterPartParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, GraphicsParameterError> {
        let end = operands
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(GraphicsParameterError::MissingLayerTerminator)?;
        let tail = &operands[end + 1..];
        let [mode, visible, count, indices @ ..] = tail else {
            return Err(GraphicsParameterError::InvalidTrailingLength { actual: tail.len() });
        };
        if indices.len() != usize::from(*count) * 2 {
            return Err(GraphicsParameterError::InvalidTrailingLength { actual: tail.len() });
        }
        Ok(Self {
            layer_name: &operands[..end],
            mode: *mode,
            visible: *visible,
            indices,
        })
    }

    pub fn indices(&self) -> impl Iterator<Item = i16> + '_ {
        self.indices
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
    }
}

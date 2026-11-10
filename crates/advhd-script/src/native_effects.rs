//! Read-only 1.9.9.10 effect diagnostics, not execution or completion semantics.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareMode {
    Ordinary {
        raw: u8,
        state_code: u8,
        marks_type_12: bool,
    },
    SpecialFe,
    SpecialFf,
}

pub fn prepare_mode(raw: u8) -> PrepareMode {
    match raw {
        254 => PrepareMode::SpecialFe,
        255 => PrepareMode::SpecialFf,
        _ => PrepareMode::Ordinary {
            raw,
            state_code: if raw < 100 { raw + 1 } else { raw - 99 },
            marks_type_12: raw >= 100,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionParameters<'a> {
    pub effect_index: i16,
    pub style: u8,
    pub primary: f32,
    pub secondary: f32,
    pub mode: u8,
    pub resource: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectDiagnosticError {
    TruncatedOperands,
    MissingTerminator,
    TrailingBytes,
    UnsupportedTiming { bits: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingPlan {
    Clear,
    Start {
        primary_ticks: u32,
        secondary_ticks: u32,
    },
}

impl<'a> TransitionParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, EffectDiagnosticError> {
        if operands.len() < 12 {
            return Err(EffectDiagnosticError::TruncatedOperands);
        }
        let end = operands[12..]
            .iter()
            .position(|b| *b == 0)
            .ok_or(EffectDiagnosticError::MissingTerminator)?
            + 12;
        if end + 1 != operands.len() {
            return Err(EffectDiagnosticError::TrailingBytes);
        }
        Ok(Self {
            effect_index: i16::from_le_bytes(operands[..2].try_into().unwrap()),
            style: operands[2],
            primary: f32::from_le_bytes(operands[3..7].try_into().unwrap()),
            secondary: f32::from_le_bytes(operands[7..11].try_into().unwrap()),
            mode: operands[11],
            resource: &operands[12..end],
        })
    }

    pub fn effective_index(&self) -> u16 {
        self.effect_index.max(0) as u16
    }

    /// `speed` is the already resolved native getEffectSpeed/fast-state value.
    pub fn timing_plan(&self, speed: i32) -> Result<TimingPlan, EffectDiagnosticError> {
        if self.primary == 0.0 {
            return Ok(TimingPlan::Clear);
        }
        let (primary, secondary) = if self.mode == 1 {
            (self.primary, self.secondary)
        } else {
            match speed {
                1 => (self.primary * 0.33, self.secondary * 0.33),
                2 => (self.primary * 0.000001, 0.0),
                _ => (self.primary, self.secondary),
            }
        };
        Ok(TimingPlan::Start {
            primary_ticks: ticks(primary * 1000.0)?,
            secondary_ticks: ticks(secondary * 1000.0)?,
        })
    }
}

fn ticks(value: f32) -> Result<u32, EffectDiagnosticError> {
    if !(0.0..2147483648.0).contains(&value) {
        return Err(EffectDiagnosticError::UnsupportedTiming {
            bits: value.to_bits(),
        });
    }
    Ok(value as u32)
}

impl std::fmt::Display for EffectDiagnosticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "native effect diagnostic: {self:?}")
    }
}
impl std::error::Error for EffectDiagnosticError {}

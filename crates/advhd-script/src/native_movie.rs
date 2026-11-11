//! Movie instruction fields for the 1.9.9.10 WS2 profile.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovieLoadParameters<'a> {
    pub layer: &'a [u8],
    pub resource: &'a [u8],
    /// Nonzero initializes the movie layer's draw-enabled state.
    pub enabled: u8,
    /// The byte passed to the native common layer constructor.
    pub draw_option: u8,
    /// Nonzero enables the original graph's audio path in the normal timing state.
    pub audio: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovieStartParameters<'a> {
    pub layer: &'a [u8],
    pub position_mode: u8,
    pub wait_mode: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovieParameterError {
    MissingTerminator,
    InvalidTrailingLength { actual: usize },
}

impl<'a> MovieLoadParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, MovieParameterError> {
        let (layer, rest) = string(operands)?;
        let (resource, tail) = string(rest)?;
        let &[enabled, draw_option, audio] = tail else {
            return Err(MovieParameterError::InvalidTrailingLength { actual: tail.len() });
        };
        Ok(Self {
            layer,
            resource,
            enabled,
            draw_option,
            audio,
        })
    }
}

impl<'a> MovieStartParameters<'a> {
    pub fn parse(operands: &'a [u8]) -> Result<Self, MovieParameterError> {
        let (layer, tail) = string(operands)?;
        let &[position_mode, wait_mode] = tail else {
            return Err(MovieParameterError::InvalidTrailingLength { actual: tail.len() });
        };
        Ok(Self {
            layer,
            position_mode,
            wait_mode,
        })
    }
}

fn string(operands: &[u8]) -> Result<(&[u8], &[u8]), MovieParameterError> {
    let terminator = operands
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(MovieParameterError::MissingTerminator)?;
    Ok((&operands[..terminator], &operands[terminator + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_every_movie_operand_and_both_wait_modes() {
        let load = MovieLoadParameters::parse(b"movie\0OP.cmv\0\x01\x01\x01").unwrap();
        assert_eq!(
            load,
            MovieLoadParameters {
                layer: b"movie",
                resource: b"OP.cmv",
                enabled: 1,
                draw_option: 1,
                audio: 1,
            }
        );
        for mode in [1, 2] {
            let operands = [b'm', 0, 0, mode];
            let start = MovieStartParameters::parse(&operands).unwrap();
            assert_eq!(start.layer, b"m");
            assert_eq!(start.position_mode, 0);
            assert_eq!(start.wait_mode, mode);
        }
        assert_eq!(
            MovieLoadParameters::parse(b"movie\0OP.cmv\0\x01\x01"),
            Err(MovieParameterError::InvalidTrailingLength { actual: 2 }),
        );
        assert_eq!(
            MovieStartParameters::parse(b"movie"),
            Err(MovieParameterError::MissingTerminator),
        );
    }
}

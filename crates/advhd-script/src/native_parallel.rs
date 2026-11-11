//! Opcode E6 operand layout in the AdvHD 1.9.9.10 sample.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelParameters {
    /// First literal: child phase threshold and entry point of the forced tail.
    pub split_pc: u32,
    /// Second literal: child dispatcher bound and initial parent continuation.
    pub end_pc: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelParameterError {
    pub operand_len: usize,
}

impl ParallelParameters {
    pub fn parse(operands: &[u8]) -> Result<Self, ParallelParameterError> {
        let [a, b, c, d, e, f, g, h] = *operands else {
            return Err(ParallelParameterError {
                operand_len: operands.len(),
            });
        };
        Ok(Self {
            split_pc: u32::from_le_bytes([a, b, c, d]),
            end_pc: u32::from_le_bytes([e, f, g, h]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn co_01_operands_are_two_literal_little_endian_offsets() {
        for (bytes, split_pc, end_pc) in [
            ([0xb6, 0x2b, 0, 0, 0x5d, 0x2d, 0, 0], 11190, 11613),
            ([0x64, 0x2f, 0, 0, 0xcd, 0x2f, 0, 0], 12132, 12237),
        ] {
            assert_eq!(
                ParallelParameters::parse(&bytes),
                Ok(ParallelParameters { split_pc, end_pc })
            );
        }
        // Structural parsing preserves all bits; runtime range checks are separate.
        assert_eq!(
            ParallelParameters::parse(&[255; 8]).unwrap().end_pc,
            u32::MAX
        );
    }

    #[test]
    fn rejects_short_or_trailing_operands() {
        for len in [0, 4, 7, 9] {
            assert_eq!(
                ParallelParameters::parse(&[0; 9][..len]),
                Err(ParallelParameterError { operand_len: len })
            );
        }
    }
}

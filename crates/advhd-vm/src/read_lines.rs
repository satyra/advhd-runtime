//! Per-script read bits observed in 457C18..457CA4. Persistence is separate.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReadLines {
    line_count: u32,
    bits: Vec<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidReadLine {
    pub line_id: u32,
    pub line_count: u32,
}
impl ReadLines {
    /// The loader supplies the known number of addressable text IDs.
    pub fn new(line_count: u32) -> Self {
        Self {
            line_count,
            bits: vec![0; (line_count as usize).div_ceil(8)],
        }
    }
    pub fn bits(&self) -> &[u8] {
        &self.bits
    }
    pub fn was_read(&self, line_id: u32) -> Result<bool, InvalidReadLine> {
        self.check(line_id)?;
        Ok(self.bits[line_id as usize / 8] & (1 << (line_id % 8)) != 0)
    }
    /// True only when a zero bit becomes one. Native increments its counter
    /// exactly for this transition, never again for an already-read line.
    pub fn mark_read(&mut self, line_id: u32) -> Result<bool, InvalidReadLine> {
        let old = self.was_read(line_id)?;
        self.bits[line_id as usize / 8] |= 1 << (line_id % 8);
        Ok(!old)
    }
    fn check(&self, line_id: u32) -> Result<(), InvalidReadLine> {
        if line_id >= self.line_count || line_id > i32::MAX as u32 {
            return Err(InvalidReadLine {
                line_id,
                line_count: self.line_count,
            });
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_handler_read_bit_observations() {
        for line in include_str!("../../../tests/compatibility/ws2-text-read-evidence.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let parts: Vec<_> = line.split_whitespace().collect();
            let id = parts[0].parse().unwrap();
            let old: bool = parts[1] == "1";
            let mut state = ReadLines::new(64);
            if old {
                state.mark_read(id).unwrap();
            }
            assert_eq!(state.was_read(id).unwrap(), old);
            assert_eq!(
                u32::from(state.mark_read(id).unwrap()),
                parts[3].parse::<u32>().unwrap()
            );
            let bytes: Vec<_> = parts[4]
                .as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
                .collect();
            assert_eq!(state.bits(), bytes);
            assert!(!state.mark_read(id).unwrap());
        }
    }
    #[test]
    fn read_input_bounds_preserve_existing_bits() {
        let mut state = ReadLines::new(9);
        state.mark_read(8).unwrap();
        for id in [9, 16, u32::MAX] {
            assert!(state.was_read(id).is_err());
            assert!(state.mark_read(id).is_err());
        }
        assert_eq!(state.bits(), [0, 1]);
        assert!(ReadLines::new(0).mark_read(0).is_err());
    }
}

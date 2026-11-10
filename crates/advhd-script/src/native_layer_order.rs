//! Observed 0x3F: u8 count followed by exactly count NUL-terminated strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerOrderParameters<'a> {
    pub patterns: Vec<&'a [u8]>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerOrderParameterError {
    MissingCount,
    MissingTerminator { index: usize },
    TrailingBytes,
}
impl<'a> LayerOrderParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, LayerOrderParameterError> {
        let (&count, mut rest) = bytes
            .split_first()
            .ok_or(LayerOrderParameterError::MissingCount)?;
        let mut patterns = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            let end = rest
                .iter()
                .position(|&b| b == 0)
                .ok_or(LayerOrderParameterError::MissingTerminator { index })?;
            patterns.push(&rest[..end]);
            rest = &rest[end + 1..];
        }
        if !rest.is_empty() {
            return Err(LayerOrderParameterError::TrailingBytes);
        }
        Ok(Self { patterns })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_count_and_bounds() {
        assert_eq!(
            LayerOrderParameters::parse(b"\x02st09\0\0")
                .unwrap()
                .patterns,
            vec![b"st09".as_slice(), b"".as_slice()]
        );
        assert_eq!(
            LayerOrderParameters::parse(b""),
            Err(LayerOrderParameterError::MissingCount)
        );
        assert_eq!(
            LayerOrderParameters::parse(b"\x02a\0b"),
            Err(LayerOrderParameterError::MissingTerminator { index: 1 })
        );
        assert_eq!(
            LayerOrderParameters::parse(b"\x00x"),
            Err(LayerOrderParameterError::TrailingBytes)
        );
        assert!(LayerOrderParameters::parse(b"\x00")
            .unwrap()
            .patterns
            .is_empty());
    }
}

//! Observed 67 fixed 25-byte operand layout, profile 1.9.9.10.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShakeParameters {
    pub kind: u8,
    pub stage: u8,
    pub repeats: i16,
    pub seconds: f32,
    pub values: [f32; 4],
    pub wait_mode: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShakeParameterError;
impl ShakeParameters {
    pub fn parse(b: &[u8]) -> Result<Self, ShakeParameterError> {
        if b.len() != 25 {
            return Err(ShakeParameterError);
        }
        Ok(Self {
            kind: b[0],
            stage: b[1],
            repeats: i16::from_le_bytes(b[2..4].try_into().unwrap()),
            seconds: f32::from_le_bytes(b[4..8].try_into().unwrap()),
            values: std::array::from_fn(|i| {
                f32::from_le_bytes(b[8 + i * 4..12 + i * 4].try_into().unwrap())
            }),
            wait_mode: b[24],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_layout_and_every_truncation() {
        let mut b = vec![3, 2, 0, 0];
        for f in [0.3f32, 20., 20., 0., 0.] {
            b.extend(f.to_le_bytes());
        }
        b.push(0);
        let p = ShakeParameters::parse(&b).unwrap();
        assert_eq!(p.values, [20., 20., 0., 0.]);
        assert_eq!(p.seconds, 0.3);
        for n in 0..25 {
            assert!(ShakeParameters::parse(&b[..n]).is_err());
        }
        b.push(0);
        assert!(ShakeParameters::parse(&b).is_err());
    }
}

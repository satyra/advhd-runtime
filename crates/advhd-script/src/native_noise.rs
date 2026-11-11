//! Native 1.9.9.10 opcode 56 effect creation and 5C named removal.
//! Field order follows the descriptor and 0x461830; bytes remain unconverted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseParameters<'a> {
    pub name: &'a [u8],
    pub kind: u8,
    pub subtype: i16,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    /// Parameters 9..11; ignored by the verified kind-5 constructor.
    pub unused_vector: [f32; 3],
    pub opacity: f32,
    /// Base object +0C; not read by the verified kind-5 draw routine.
    pub base_value: f32,
    /// Parameter 14; ignored by kind 5, retained for other kinds.
    pub kind_option: u8,
    pub minimum: f32,
    pub maximum: f32,
    pub granularity: [f32; 2],
    pub attachment_flag: u8,
    pub first_index: i16,
    pub first_layer: &'a [u8],
    pub second_index: i16,
    pub second_layer: &'a [u8],
    pub resource: &'a [u8],
    /// Seconds, consumed only when native global transition setting is >= 1.
    pub transition_seconds: f32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseParameterError {
    Truncated,
    MissingTerminator,
    TrailingBytes { actual: usize },
}
struct Fields<'a> {
    bytes: &'a [u8],
}
impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], NoiseParameterError> {
        let value = self
            .bytes
            .get(..N)
            .ok_or(NoiseParameterError::Truncated)?
            .try_into()
            .unwrap();
        self.bytes = &self.bytes[N..];
        Ok(value)
    }
    fn string(&mut self) -> Result<&'a [u8], NoiseParameterError> {
        let n = self
            .bytes
            .iter()
            .position(|b| *b == 0)
            .ok_or(NoiseParameterError::MissingTerminator)?;
        let value = &self.bytes[..n];
        self.bytes = &self.bytes[n + 1..];
        Ok(value)
    }
    fn float(&mut self) -> Result<f32, NoiseParameterError> {
        Ok(f32::from_le_bytes(self.take()?))
    }
    fn vector(&mut self) -> Result<[f32; 3], NoiseParameterError> {
        Ok([self.float()?, self.float()?, self.float()?])
    }
    fn finish(self) -> Result<(), NoiseParameterError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(NoiseParameterError::TrailingBytes {
                actual: self.bytes.len(),
            })
        }
    }
}
impl<'a> NoiseParameters<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, NoiseParameterError> {
        let mut f = Fields { bytes };
        let p = Self {
            name: f.string()?,
            kind: f.take::<1>()?[0],
            subtype: i16::from_le_bytes(f.take()?),
            position: f.vector()?,
            rotation: f.vector()?,
            unused_vector: f.vector()?,
            opacity: f.float()?,
            base_value: f.float()?,
            kind_option: f.take::<1>()?[0],
            minimum: f.float()?,
            maximum: f.float()?,
            granularity: [f.float()?, f.float()?],
            attachment_flag: f.take::<1>()?[0],
            first_index: i16::from_le_bytes(f.take()?),
            first_layer: f.string()?,
            second_index: i16::from_le_bytes(f.take()?),
            second_layer: f.string()?,
            resource: f.string()?,
            transition_seconds: f.float()?,
        };
        f.finish()?;
        Ok(p)
    }
}
pub fn parse_noise_remove(bytes: &[u8]) -> Result<&[u8], NoiseParameterError> {
    let mut f = Fields { bytes };
    let name = f.string()?;
    f.finish()?;
    Ok(name)
}

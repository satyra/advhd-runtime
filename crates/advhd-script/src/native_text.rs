//! 1.9.9.10 text operands. Encoding belongs to the selected game adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextParameterError;

fn string(b: &[u8]) -> Result<(&[u8], &[u8]), TextParameterError> {
    let n = b.iter().position(|&v| v == 0).ok_or(TextParameterError)?;
    Ok((&b[..n], &b[n + 1..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerParameters<'a> {
    pub name: &'a [u8],
    pub flag: u8,
}
impl<'a> SpeakerParameters<'a> {
    pub fn parse(b: &'a [u8]) -> Result<Self, TextParameterError> {
        let (name, tail) = string(b)?;
        let &[flag] = tail else {
            return Err(TextParameterError);
        };
        Ok(Self { name, flag })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextParameters<'a> {
    pub line_id: u32,
    pub voice_slot: &'a [u8],
    pub text: &'a [u8],
    pub flag: u8,
}
impl<'a> TextParameters<'a> {
    pub fn parse(b: &'a [u8]) -> Result<Self, TextParameterError> {
        let head = b.get(..4).ok_or(TextParameterError)?;
        let (voice_slot, rest) = string(&b[4..])?;
        let (text, tail) = string(rest)?;
        let &[flag] = tail else {
            return Err(TextParameterError);
        };
        Ok(Self {
            line_id: u32::from_le_bytes(head.try_into().unwrap()),
            voice_slot,
            text,
            flag,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operands_preserve_encoded_bytes_and_reject_bad_boundaries() {
        let b = [
            0x78, 0x56, 0x34, 0x12, b'c', 0, 0x81, 0x82, b'%', b'K', 0, 255,
        ];
        let p = TextParameters::parse(&b).unwrap();
        assert_eq!(p.line_id, 0x12345678);
        assert_eq!(p.voice_slot, b"c");
        assert_eq!(p.text, &[0x81, 0x82, b'%', b'K']);
        assert_eq!(p.flag, 255);
        for n in 0..b.len() {
            assert!(TextParameters::parse(&b[..n]).is_err());
        }
        let mut extra = b.to_vec();
        extra.push(0);
        assert!(TextParameters::parse(&extra).is_err());
        assert_eq!(
            SpeakerParameters::parse(&[0, 255]).unwrap(),
            SpeakerParameters {
                name: b"",
                flag: 255
            }
        );
        for b in [&[][..], &[0][..], &[1, 2][..], &[0, 0, 0][..]] {
            assert!(SpeakerParameters::parse(b).is_err());
        }
    }
}

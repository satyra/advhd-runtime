//! AdvHD 1.9.9.10 PAN2 actor references and native mono output matrix.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PanReference {
    pub image_prefix: Vec<u8>,
    pub reference: f32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PanSlot {
    pub name: Vec<u8>,
    pub images: Vec<PanReference>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PanTable(pub Vec<PanSlot>);

impl PanTable {
    /// Native 4D0360: bytes are retained until the host's configured name decoder.
    pub fn parse(bytes: &[u8]) -> Result<Self, usize> {
        fn take<'a>(bytes: &mut &'a [u8], size: usize) -> Result<&'a [u8], ()> {
            let (head, rest) = bytes.split_at_checked(size).ok_or(())?;
            *bytes = rest;
            Ok(head)
        }
        fn number(bytes: &mut &[u8]) -> Result<u32, ()> {
            Ok(u32::from_le_bytes(take(bytes, 4)?.try_into().unwrap()))
        }
        fn name(bytes: &mut &[u8]) -> Result<Vec<u8>, ()> {
            let end = bytes.iter().position(|&b| b == 0).ok_or(())?;
            let value = take(bytes, end + 1)?;
            Ok(value[..end].to_vec())
        }
        let mut remaining = bytes;
        let result = (|| {
            if take(&mut remaining, 4)? != b"PAN2" {
                return Err(());
            }
            let count = number(&mut remaining)?;
            let mut slots = Vec::new();
            for _ in 0..count {
                let slot = name(&mut remaining)?;
                let count = number(&mut remaining)?;
                let mut images = Vec::new();
                for _ in 0..count {
                    let reference = f32::from_bits(number(&mut remaining)?);
                    if !reference.is_finite() {
                        return Err(());
                    }
                    images.push(PanReference {
                        reference,
                        image_prefix: name(&mut remaining)?,
                    });
                }
                slots.push(PanSlot { name: slot, images });
            }
            if !remaining.is_empty() {
                return Err(());
            }
            Ok(Self(slots))
        })();
        result.map_err(|()| bytes.len() - remaining.len())
    }

    /// 4D0C90/4D0E70 compare exact slot and case-insensitive image-stem-length prefix.
    /// This host profile has ASCII names; other encodings require the native decoder.
    pub fn reference(&self, slot: &[u8], image_stem: &[u8]) -> Option<f32> {
        assert!(
            slot.is_ascii() && image_stem.is_ascii(),
            "PAN2 name decoding required"
        );
        self.0
            .iter()
            .find(|s| s.name == slot)?
            .images
            .iter()
            .find(|i| {
                i.image_prefix
                    .get(..image_stem.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(image_stem))
            })
            .map(|i| i.reference)
    }
}

/// 499210 truncates before clamping and again after its 0.75 attenuation.
pub fn associated_pan(
    projected_x: f32,
    reference: f32,
    image_width: u32,
    viewport_width: u32,
) -> i16 {
    let denominator = f64::from(image_width / 2 + viewport_width / 2);
    let pan = (f64::from(projected_x - reference) / denominator * 1000.0) as i32;
    (pan.clamp(-1000, 1000) as f64 * 0.75) as i16
}

/// 4F2CE0 configures these coefficients only for a one-channel source.
pub fn mono_pan_matrix(pan: i16) -> [f32; 2] {
    let value = (f32::from(pan) / 1000.0).clamp(-1.0, 1.0);
    [0.5 * (1.0 - value), 0.5 * (1.0 + value)]
}

/// 48B560/489C00 for the runtime's supported planar, default-pivot layers.
/// The global matrix precedes the local matrix; yaw is zeroed by 499210.
pub fn planar_pan_x(
    image: [u32; 2],
    viewport: [u32; 2],
    position: [f32; 2],
    scale: [f32; 2],
    roll_degrees: f32,
    world_scale: [f32; 2],
) -> f32 {
    let half = [image[0] as f32 * 0.5, image[1] as f32 * 0.5];
    let gx = (viewport[0] as f32 * 0.5 - position[0]) * (1.0 - world_scale[0]);
    let gy = (2.0 * (image[1] / 2) as f32 - viewport[1] as f32 * 0.5 + position[1])
        * (1.0 - world_scale[1]);
    let (sin, cos) = (roll_degrees * f32::from_bits(0x3c8efa35)).sin_cos();
    ((gx - half[0]) * cos - (gy - half[1]) * sin) * scale[0] + half[0] + position[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pan2_reference_and_native_rounding() {
        let mut bytes = b"PAN2\x01\0\0\0charANN\0\x01\0\0\0".to_vec();
        bytes.extend(308f32.to_le_bytes());
        bytes.extend(b"ST02A_S\0");
        let table = PanTable::parse(&bytes).unwrap();
        assert_eq!(table.reference(b"charANN", b"st02a_s"), Some(308.0));
        assert_eq!(table.reference(b"charann", b"ST02A_S"), None);
        assert_eq!(table.reference(b"charANN", b"ST02A_S_extra"), None);
        assert!(PanTable::parse(&bytes[..bytes.len() - 1]).is_err());
        assert_eq!(associated_pan(0.0, 308.0, 768, 1280), -225);
        assert_eq!(associated_pan(10000.0, 0.0, 768, 1280), 750);
        assert_eq!(mono_pan_matrix(0), [0.5, 0.5]);
        assert_eq!(mono_pan_matrix(-1000), [1.0, 0.0]);
        assert_eq!(mono_pan_matrix(1000), [0.0, 1.0]);
        for (x, local, world, projected, pan) in [
            (652., 1., 1., 652., 203),
            (652., 1., 1.5, 498., 111),
            (652., 0.8, 1.5, 590.4, 166),
            (0., 1., 1.5, -480., -465),
            (2000., 1., 1., 2000., 750),
        ] {
            let value = planar_pan_x(
                [616, 1080],
                [1920, 1080],
                [x, 0.],
                [local, 1.],
                0.,
                [world, 1.],
            );
            assert!((value - projected).abs() < 0.001);
            assert_eq!(associated_pan(value, 308., 616, 1920), pan);
        }
    }
}

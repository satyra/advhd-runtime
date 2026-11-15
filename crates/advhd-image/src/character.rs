use crate::{decode_png_rgba8, DecodedImage, Pna, PngDecodeError, PngDecodeLimits};
use std::rc::Rc;

#[derive(Debug)]
pub enum CharacterImageError {
    Canvas { width: u32, height: u32 },
    Record { index: i16 },
    UnsupportedPart { index: i16 },
    Decode { index: i16, source: PngDecodeError },
}

/// A session cache must return only images decoded successfully from this
/// immutable PNA and under the exact supplied PNG limits. Record/layout and
/// decoded dimensions are still checked by the compositor on every use.
pub trait CharacterPartCache {
    fn lookup(&mut self, index: i16, limits: PngDecodeLimits) -> Option<Rc<DecodedImage>>;
    fn store(&mut self, index: i16, limits: PngDecodeLimits, image: Rc<DecodedImage>);
}
struct UncachedParts;
impl CharacterPartCache for UncachedParts {
    fn lookup(&mut self, _: i16, _: PngDecodeLimits) -> Option<Rc<DecodedImage>> {
        None
    }
    fn store(&mut self, _: i16, _: PngDecodeLimits, _: Rc<DecodedImage>) {}
}

impl Pna<'_> {
    /// Native 4D3EC0 processes visible leaf records in descending file order.
    /// Marker children have no pixels. The transparent target uses the same
    /// source-alpha blend for all four components.
    pub fn composite_character(
        &self,
        selected: &[i16],
        limits: PngDecodeLimits,
    ) -> Result<DecodedImage, CharacterImageError> {
        self.composite_character_with_cache(selected, limits, &mut UncachedParts)
    }

    /// The same selection, validation, ordering and blending as the uncached
    /// compositor; only successful embedded PNG results may be reused.
    pub fn composite_character_with_cache(
        &self,
        selected: &[i16],
        limits: PngDecodeLimits,
        cache: &mut impl CharacterPartCache,
    ) -> Result<DecodedImage, CharacterImageError> {
        let (width, height) = self.canvas_size();
        let bytes = usize::try_from(u64::from(width) * u64::from(height))
            .ok()
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|&bytes| bytes != 0 && bytes <= limits.max_output_bytes)
            .ok_or(CharacterImageError::Canvas { width, height })?;
        let mut indices = selected.to_vec();
        indices.sort_unstable();
        indices.dedup();
        let mut rgba = vec![0; bytes];
        for &index in indices.iter().rev() {
            let part = self
                .records()
                .get(index as usize)
                .ok_or(CharacterImageError::Record { index })?;
            let record = part.raw_record();
            if record[..4] != [0; 4]
                || record[24..28] != [0; 4]
                || record[28..36] != 1.0f64.to_le_bytes()
            {
                return Err(CharacterImageError::UnsupportedPart { index });
            }
            let cached = cache.lookup(index, limits);
            let missing = cached.is_none();
            let image = match cached {
                Some(image) => image,
                None => Rc::new(
                    decode_png_rgba8(part.payload(), limits)
                        .map_err(|source| CharacterImageError::Decode { index, source })?,
                ),
            };
            if (image.width(), image.height()) != (part.width(), part.height()) {
                return Err(CharacterImageError::UnsupportedPart { index });
            }
            if missing {
                cache.store(index, limits, image.clone());
            }
            for y in 0..image.height() {
                let dest_y = i64::from(part.y()) + i64::from(y);
                if !(0..i64::from(height)).contains(&dest_y) {
                    continue;
                }
                for x in 0..image.width() {
                    let dest_x = i64::from(part.x()) + i64::from(x);
                    if !(0..i64::from(width)).contains(&dest_x) {
                        continue;
                    }
                    let source = (y as usize * image.width() as usize + x as usize) * 4;
                    let dest = (dest_y as usize * width as usize + dest_x as usize) * 4;
                    let alpha = u32::from(image.rgba()[source + 3]);
                    for channel in 0..4 {
                        rgba[dest + channel] = ((u32::from(image.rgba()[source + channel]) * alpha
                            + u32::from(rgba[dest + channel]) * (255 - alpha)
                            + 127)
                            / 255) as u8;
                    }
                }
            }
        }
        Ok(DecodedImage {
            width,
            height,
            rgba,
        })
    }
}

//! CPU still-frame reference for the development probe. No platform APIs.
//! Positive scale and planar rotation with nearest-neighbour CPU sampling.

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha 0xAARRGGBB pixels in top-to-bottom order.
    pub argb: Vec<i32>,
}

pub(crate) struct LayerTransform {
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub z_degrees: f32,
}

impl Frame {
    pub(crate) fn shifted(&self, offset: [f32; 2]) -> Self {
        let [dx, dy] = offset.map(|value| value.round() as i64);
        let width = i64::from(self.width);
        let height = i64::from(self.height);
        let mut frame = Self::black(self.width, self.height);
        let x0 = dx.max(0);
        let x1 = (width + dx).min(width);
        if x0 < x1 {
            let count = (x1 - x0) as usize;
            for y in dy.max(0)..(height + dy).min(height) {
                let start = (y * width + x0) as usize;
                let source = ((y - dy) * width + x0 - dx) as usize;
                frame.argb[start..start + count]
                    .copy_from_slice(&self.argb[source..source + count]);
            }
        }
        frame
    }

    /// bltMask BasicTech P1 for the opaque, same-size captured canvas.
    pub fn masked_transition(&self, next: &Self, mask_red: &[u8], progress: f32) -> Self {
        assert_eq!((self.width, self.height), (next.width, next.height));
        assert_eq!(self.argb.len(), mask_red.len());
        let remaining = 1.0 - progress;
        let argb = self
            .argb
            .iter()
            .zip(&next.argb)
            .zip(mask_red)
            .map(|((&old, &new), &red)| {
                let opacity = (f32::from(red) / 255.0 + 2.0 * remaining - 1.0).clamp(0.0, 1.0);
                let [_, r0, g0, b0] = old.to_be_bytes();
                let [_, r1, g1, b1] = new.to_be_bytes();
                let mix =
                    |a, b| (f32::from(a) * opacity + f32::from(b) * (1.0 - opacity)).round() as u8;
                i32::from_be_bytes([255, mix(r0, r1), mix(g0, g1), mix(b0, b1)])
            })
            .collect();
        Self {
            width: self.width,
            height: self.height,
            argb,
        }
    }

    pub(crate) fn scene_effects(&mut self, effects: &[advhd_vm::LayerEffect]) {
        if effects.is_empty() {
            return;
        }
        let rgba = self
            .argb
            .iter()
            .flat_map(|pixel| {
                let [a, r, g, b] = pixel.to_be_bytes();
                [r, g, b, a]
            })
            .collect();
        self.composite_effects(rgba, effects);
    }

    pub fn black(width: u32, height: u32) -> Self {
        assert!(width > 0 && height > 0);
        let count = usize::try_from(u64::from(width) * u64::from(height)).unwrap();
        Self {
            width,
            height,
            argb: vec![0xff000000_u32 as i32; count],
        }
    }

    /// Verified opacity-one FilmTex pass after its attached layer. The duplicate
    /// node uses the same pre-effect input, so it must not multiply twice.
    pub fn film_noise(&mut self, effect: &advhd_vm::noise::NoiseEffect) {
        assert_eq!(effect.opacity, 1.0);
        let dimensions = [self.width, self.height];
        let texture = effect.film_texture(self.width, self.height);
        for y in 0..self.height {
            for x in 0..self.width {
                let (_, uv) = effect.sample_coordinates(
                    [x as f32 / self.width as f32, y as f32 / self.height as f32],
                    dimensions,
                );
                let gain = advhd_vm::noise::sample_film_texture(&texture, dimensions, uv);
                let pixel = &mut self.argb[(y * self.width + x) as usize];
                let source = *pixel as u32;
                let mut shaded = 0xff000000u32;
                for shift in [16, 8, 0] {
                    shaded |= ((((source >> shift) & 255) as f32 * gain).round() as u32) << shift;
                }
                *pixel = shaded as i32;
            }
        }
    }

    /// Native 48B560 + standard-image default pivots from 4E65A8:
    /// image centre remains at (position + image centre) while scaling.
    pub fn standard(
        &mut self,
        size: [u32; 2],
        rgba: &[u8],
        position: [f32; 2],
        scale: [f32; 2],
        color: [f32; 4],
        effects: &[advhd_vm::LayerEffect],
    ) {
        self.standard_transformed(
            size,
            rgba,
            LayerTransform {
                position,
                scale,
                z_degrees: 0.0,
            },
            color,
            effects,
            None,
        );
    }

    pub(crate) fn standard_transformed(
        &mut self,
        size: [u32; 2],
        rgba: &[u8],
        transform: LayerTransform,
        color: [f32; 4],
        effects: &[advhd_vm::LayerEffect],
        mask: Option<(&advhd_image::DecodedImage, [f32; 2])>,
    ) {
        let LayerTransform {
            position,
            scale,
            z_degrees,
        } = transform;
        let [w, h] = size;
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len() as u64, u64::from(w) * u64::from(h) * 4);
        assert!(position.iter().all(|v| v.is_finite()));
        assert!(scale.iter().all(|v| v.is_finite() && *v > 0.0));
        assert!(color.iter().all(|value| value.is_finite()));
        let left = position[0] + w as f32 * 0.5 * (1.0 - scale[0]);
        let top = position[1] + h as f32 * 0.5 * (1.0 - scale[1]);
        let centre = [w as f32 * 0.5, h as f32 * 0.5];
        assert!(z_degrees.is_finite());
        // Native 48B647 multiplies degrees by this f32 radians coefficient.
        let (sin, cos) = (z_degrees * f32::from_bits(0x3c8efa35)).sin_cos();
        let postprocess = effects
            .iter()
            .any(|effect| *effect != advhd_vm::LayerEffect::Monochrome);
        assert!(
            mask.is_none() || !postprocess,
            "mask with postprocessing is unverified"
        );
        let mask = mask.map(|(image, offset)| {
            let mask_width = image.width() as f32;
            let mask_height = image.height() as f32;
            let fits = image.width() <= w && image.height() <= h;
            // Native 4C4D44/4C4E3A choose the sign for both axes together.
            let sign = if fits { -1.0 } else { 1.0 };
            let scale = [
                (w as f32 / mask_width).min(1.0),
                (h as f32 / mask_height).min(1.0),
            ];
            let shift = [
                sign * offset[0] / mask_width,
                sign * offset[1] / mask_height,
            ];
            (image, scale, shift)
        });
        let mut target = if postprocess {
            vec![0; self.argb.len() * 4]
        } else {
            Vec::new()
        };
        for y in 0..self.height {
            let unrotated_y = ((y as f32 + 0.5 - top) / scale[1]).floor();
            if z_degrees == 0.0 && !(0.0..h as f32).contains(&unrotated_y) {
                continue;
            }
            for x in 0..self.width {
                let (sx, sy) = if z_degrees == 0.0 {
                    (((x as f32 + 0.5 - left) / scale[0]).floor(), unrotated_y)
                } else {
                    let dx = (x as f32 + 0.5 - position[0] - centre[0]) / scale[0];
                    let dy = (y as f32 + 0.5 - position[1] - centre[1]) / scale[1];
                    (
                        (centre[0] + cos * dx - sin * dy).floor(),
                        (centre[1] + sin * dx + cos * dy).floor(),
                    )
                };
                if !(0.0..w as f32).contains(&sx) || !(0.0..h as f32).contains(&sy) {
                    continue;
                }
                let src = &rgba[((sy as usize * w as usize + sx as usize) * 4)..][..4];
                if postprocess {
                    let index = (y as usize * self.width as usize + x as usize) * 4;
                    let alpha = f32::from(src[3]) * color[3] / 255.0;
                    for ((out, input), tint) in
                        target[index..index + 4].iter_mut().zip(src).zip(color)
                    {
                        *out = (f32::from(*input) * tint * alpha).round() as u8;
                    }
                    continue;
                }
                let dst = &mut self.argb[y as usize * self.width as usize + x as usize];
                let mut sample = [src[0], src[1], src[2], src[3]];
                if color != [1.0; 4] {
                    for (value, gain) in sample.iter_mut().zip(color) {
                        *value = (f32::from(*value) * gain).round() as u8;
                    }
                }
                for effect in effects {
                    match effect {
                        advhd_vm::LayerEffect::Monochrome => {
                            let luminance = f32::from(sample[0]) * f32::from_bits(0x3e990afe)
                                + f32::from(sample[1]) * f32::from_bits(0x3f162c23)
                                + f32::from(sample[2]) * f32::from_bits(0x3dea7371);
                            sample[..3].fill(luminance.round() as u8);
                        }
                        _ => unreachable!("blur uses its render target path"),
                    }
                }
                let mut a = u32::from(sample[3]);
                if let Some((mask, scale, shift)) = mask {
                    let u = (sx + 0.5) / w as f32 * scale[0] + shift[0];
                    let v = (sy + 0.5) / h as f32 * scale[1] + shift[1];
                    a = (a as f32 * sample_mask_red(mask, u, v) / 255.0).round() as u32;
                }
                let old = *dst as u32;
                let mut result = 0xff000000;
                for (channel, shift) in [(0, 16), (1, 8), (2, 0)] {
                    let mixed =
                        (u32::from(sample[channel]) * a + ((old >> shift) & 255) * (255 - a) + 127)
                            / 255;
                    result |= mixed << shift;
                }
                *dst = result as i32;
            }
        }
        if postprocess {
            self.composite_effects(target, effects);
        }
    }

    fn composite_effects(&mut self, mut source: Vec<u8>, effects: &[advhd_vm::LayerEffect]) {
        use crate::blur::{bloom_pass_rgba8, blur_pass_rgba8, BlurDirection};
        use advhd_vm::LayerEffect;
        let mut destination = vec![0; source.len()];
        let original = effects
            .contains(&LayerEffect::ColorCombine)
            .then(|| source.clone());
        for effect in effects {
            let (direction, bloom) = match effect {
                LayerEffect::BlurHorizontal => (BlurDirection::Horizontal, false),
                LayerEffect::BloomHorizontal => (BlurDirection::Horizontal, true),
                LayerEffect::BlurVertical => (BlurDirection::Vertical, false),
                LayerEffect::BloomVertical => (BlurDirection::Vertical, true),
                LayerEffect::ColorCombine => {
                    // The scene sampler is bound to the initial layer target.
                    // Only the source sampler advances through the pass queue.
                    for (pixel, original) in source
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(original.as_ref().unwrap().as_chunks::<4>().0)
                    {
                        for channel in 0..3 {
                            pixel[channel] = pixel[channel].saturating_add(original[channel]);
                        }
                        pixel[3] = original[3];
                    }
                    continue;
                }
                LayerEffect::Monochrome => {
                    for pixel in source.as_chunks_mut::<4>().0 {
                        let luminance = f32::from(pixel[0]) * f32::from_bits(0x3e990afe)
                            + f32::from(pixel[1]) * f32::from_bits(0x3f162c23)
                            + f32::from(pixel[2]) * f32::from_bits(0x3dea7371);
                        pixel[..3].fill(luminance.round() as u8);
                    }
                    continue;
                }
            };
            let filter = if bloom {
                bloom_pass_rgba8
            } else {
                blur_pass_rgba8
            };
            filter(
                &source,
                &mut destination,
                [self.width, self.height],
                direction,
            );
            std::mem::swap(&mut source, &mut destination);
        }
        // bltBasic pass 1 composites the final effect target over the scene.
        for (dst, sample) in self.argb.iter_mut().zip(source.as_chunks::<4>().0) {
            let old = *dst as u32;
            let alpha = u32::from(sample[3]);
            let mut result = 0xff000000;
            for (channel, shift) in [(0, 16), (1, 8), (2, 0)] {
                let mixed = (u32::from(sample[channel]) * alpha
                    + ((old >> shift) & 255) * (255 - alpha)
                    + 127)
                    / 255;
                result |= mixed << shift;
            }
            *dst = result as i32;
        }
    }
}

fn sample_mask_red(mask: &advhd_image::DecodedImage, u: f32, v: f32) -> f32 {
    let w = mask.width() as usize;
    let h = mask.height() as usize;
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = x as usize;
    let y0 = y as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let red = |x, y| f32::from(mask.rgba()[(y * w + x) * 4]);
    let top = red(x0, y0) + (red(x1, y0) - red(x0, y0)) * x.fract();
    let bottom = red(x0, y1) + (red(x1, y1) - red(x0, y1)) * x.fract();
    top + (bottom - top) * y.fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_transition_uses_red_channel_and_keeps_both_endpoints() {
        let mut old = Frame::black(3, 1);
        old.argb.fill(0xffff0000u32 as i32);
        let mut next = Frame::black(3, 1);
        next.argb.fill(0xff0000ffu32 as i32);
        let mask = [0, 128, 255];
        assert_eq!(old.masked_transition(&next, &mask, 0.0).argb, old.argb);
        assert_eq!(old.masked_transition(&next, &mask, 1.0).argb, next.argb);
        assert_eq!(
            old.masked_transition(&next, &mask, 0.5).argb,
            [
                0xff0000ffu32 as i32,
                0xff80007fu32 as i32,
                0xffff0000u32 as i32
            ]
        );
    }

    #[test]
    fn scene_blur_filters_the_composited_canvas_in_pass_order() {
        use advhd_vm::LayerEffect::{BlurHorizontal, BlurVertical};
        let mut frame = Frame::black(11, 11);
        frame.standard([1, 1], &[255; 4], [5.0; 2], [1.0; 2], [1.0; 4], &[]);
        frame.scene_effects(&[BlurHorizontal, BlurHorizontal, BlurVertical]);
        let rgb = |x: usize, y: usize| frame.argb[y * 11 + x] as u32 & 0x00ff_ffff;
        assert!(rgb(0, 5) > 0);
        assert!(rgb(5, 1) > 0);
        assert_eq!(rgb(5, 0), 0);
    }
    #[test]
    fn secondary_layer_mask_uses_red_and_spans_the_source_quad() {
        let png = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 96, 96,
            248, 255, 255, 255, 127, 6, 6, 0, 17, 247, 3, 253, 191, 193, 40, 184, 0, 0, 0, 0, 73,
            69, 78, 68, 174, 66, 96, 130,
        ];
        let mask = advhd_image::decode_png_rgba8(&png, Default::default()).unwrap();
        let mut frame = Frame::black(4, 1);
        frame.standard_transformed(
            [4, 1],
            &[255, 0, 0, 255].repeat(4),
            LayerTransform {
                position: [0.0; 2],
                scale: [1.0; 2],
                z_degrees: 0.0,
            },
            [1.0; 4],
            &[],
            Some((&mask, [0.0; 2])),
        );
        assert_eq!(
            frame
                .argb
                .iter()
                .map(|pixel| (pixel >> 16) & 255)
                .collect::<Vec<_>>(),
            [0, 64, 191, 255]
        );
    }

    #[test]
    fn positive_z_rotation_moves_right_of_centre_up() {
        let mut frame = Frame::black(3, 3);
        let mut rgba = [0; 36];
        rgba[20..24].copy_from_slice(&[255, 0, 0, 255]);
        frame.standard_transformed(
            [3, 3],
            &rgba,
            LayerTransform {
                position: [0.0; 2],
                scale: [1.0; 2],
                z_degrees: 90.0,
            },
            [1.0; 4],
            &[],
            None,
        );
        assert_eq!(frame.argb[1], 0xffff0000_u32 as i32);
        assert_eq!(frame.argb[5], 0xff000000_u32 as i32);
    }

    #[test]
    fn blur_uses_transparent_layer_target_before_scene_blend() {
        use advhd_vm::LayerEffect::{BlurHorizontal, BlurVertical};
        let mut f = Frame::black(1, 1);
        f.standard(
            [1, 1],
            &[255, 0, 0, 128],
            [0.0; 2],
            [1.0; 2],
            [1.0; 4],
            &[BlurHorizontal, BlurHorizontal, BlurVertical, BlurVertical],
        );
        assert_eq!(f.argb, [0xff200000u32 as i32]);
    }

    #[test]
    fn translated_clipped_layer_and_transparent_pixels_preserve_backdrop() {
        let mut f = Frame::black(2, 1);
        f.standard(
            [2, 1],
            &[255, 0, 0, 255, 0, 255, 0, 255],
            [-1.0, 0.0],
            [1.0, 1.0],
            [1.0; 4],
            &[],
        );
        f.standard(
            [2, 1],
            &[0, 0, 255, 128, 255, 255, 255, 0],
            [0.0, 0.0],
            [1.0, 1.0],
            [1.0; 4],
            &[],
        );
        assert_eq!(f.argb, [0xff007f80u32 as i32, 0xff000000u32 as i32]);
    }
    #[test]
    fn monochrome_uses_original_weights_and_retains_alpha() {
        let mut frame = Frame::black(1, 1);
        frame.standard(
            [1, 1],
            &[255, 0, 0, 128],
            [0.0; 2],
            [1.0; 2],
            [1.0; 4],
            &[advhd_vm::LayerEffect::Monochrome],
        );
        assert_eq!(frame.argb, [0xff262626u32 as i32]);
    }

    #[test]
    fn scaling_uses_image_centre_not_top_left() {
        let mut f = Frame::black(4, 1);
        f.standard(
            [2, 1],
            &[255, 0, 0, 255, 0, 255, 0, 255],
            [1.0, 0.0],
            [2.0, 1.0],
            [1.0; 4],
            &[],
        );
        assert_eq!(
            f.argb,
            [
                0xffff0000u32 as i32,
                0xffff0000u32 as i32,
                0xff00ff00u32 as i32,
                0xff00ff00u32 as i32
            ]
        );
    }
}

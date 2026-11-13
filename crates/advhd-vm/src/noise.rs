//! Native kind-5 FilmTex/Noise.fx effect math. No platform rendering or assets.
use crate::rain::{RainConfig, RainEffect, RainRandom};
use advhd_script::native_noise::NoiseParameters;
use std::collections::BTreeMap;

pub enum NamedEffect {
    Noise(NoiseEffect),
    Rain(RainEffect),
}

#[derive(Default)]
pub struct NamedEffects {
    effects: BTreeMap<Vec<u16>, NamedEffect>,
    random: RainRandom,
}

impl NamedEffects {
    pub fn effects(&self) -> &BTreeMap<Vec<u16>, NamedEffect> {
        &self.effects
    }

    pub fn has_rain(&self) -> bool {
        self.effects
            .values()
            .any(|effect| matches!(effect, NamedEffect::Rain(_)))
    }

    pub fn advance(&mut self, elapsed: u32) -> bool {
        let mut moved = false;
        for effect in self.effects.values_mut() {
            if let NamedEffect::Rain(rain) = effect {
                rain.advance(elapsed, &mut self.random);
                moved = true;
            }
        }
        moved
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseEffect {
    pub name: Vec<u16>,
    pub subtype: i16,
    pub opacity: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub granularity: [f32; 2],
    pub attachment_flag: bool,
    pub first_index: i16,
    pub first_layer: Vec<u16>,
    pub second_index: i16,
    pub second_layer: Vec<u16>,
    pub phase: [f32; 2],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseError {
    UnsupportedParameters,
}
impl NoiseEffect {
    /// Name conversion is supplied by the same host contract as scene layers.
    /// Current execution support covers the observed CO_01 film configuration.
    pub fn from_parameters(
        p: NoiseParameters<'_>,
        mut decode: impl FnMut(&[u8]) -> Vec<u16>,
    ) -> Result<Self, NoiseError> {
        if p.kind != 5
            || p.subtype != 1
            || p.position != [0.; 3]
            || p.rotation != [0.; 3]
            || p.unused_vector != [1.; 3]
            || p.base_value != 0.
            || p.kind_option != 1
            || p.attachment_flag != 1
            || p.first_index != 0
            || p.second_index != 0
            || p.first_layer != p.second_layer
            || !p.resource.is_empty()
            || p.transition_seconds != 0.
            || ![
                p.opacity,
                p.minimum,
                p.maximum,
                p.granularity[0],
                p.granularity[1],
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(NoiseError::UnsupportedParameters);
        }
        Ok(Self {
            name: decode(p.name),
            subtype: p.subtype,
            opacity: p.opacity,
            minimum: p.minimum,
            maximum: p.maximum,
            granularity: p.granularity,
            attachment_flag: true,
            first_index: p.first_index,
            first_layer: decode(p.first_layer),
            second_index: p.second_index,
            second_layer: decode(p.second_layer),
            phase: [0.; 2],
        })
    }
    /// 4CF370: two independent unsigned 32-bit RNG results, divided in double
    /// precision by 0xFFFFFFFF, then rounded to float. Call once per scene update.
    pub fn update_phase(&mut self, mut random: impl FnMut() -> u32) {
        self.phase = [random(), random()].map(|x| (x as f64 / u32::MAX as f64) as f32);
    }
    /// Noise.fx samples image at uv+halfTexel, noise at frac(that+phase).
    pub fn sample_coordinates(&self, uv: [f32; 2], dimensions: [u32; 2]) -> ([f32; 2], [f32; 2]) {
        let image = [
            uv[0] + 0.5 / dimensions[0] as f32,
            uv[1] + 0.5 / dimensions[1] as f32,
        ];
        let noise = [image[0] + self.phase[0], image[1] + self.phase[1]].map(|x| x - x.floor());
        (image, noise)
    }
    /// Pixel shader multiplication, before the caller's native blend state.
    pub fn shade(&self, image: [f32; 4], noise: [f32; 4]) -> [f32; 4] {
        [
            image[0] * noise[0],
            image[1] * noise[1],
            image[2] * noise[2],
            image[3] * self.opacity * noise[3],
        ]
    }
}

use std::sync::OnceLock;

/// Independent reconstruction of the scalar slice of D3DX's noise3 primitive.
/// Tables are generated from the CRT seed and rejection sampling; no DLL data
/// or game resources are embedded. Verified against the original DLL oracle.
pub fn scalar_noise(coordinate: f32) -> f32 {
    let gradients = scalar_gradients();
    let shifted = coordinate + 10000.0;
    let integer = shifted as i32;
    let fraction = shifted - integer as f32;
    let fade = (3.0 - 2.0 * fraction) * (fraction * fraction);
    let left = fraction * gradients[(integer & 255) as usize];
    let right = (fraction - 1.0) * gradients[((integer + 1) & 255) as usize];
    ((right - left) * fade + left) * 1.5
}

fn scalar_gradients() -> &'static [f32; 256] {
    static GRADIENTS: OnceLock<[f32; 256]> = OnceLock::new();
    GRADIENTS.get_or_init(|| {
        let mut seed = 1u32;
        let mut random = || {
            seed = seed.wrapping_mul(214013).wrapping_add(2531011);
            (seed >> 16) & 32767
        };
        let mut gradients = [0.0; 256];
        for gradient in &mut gradients {
            let vector = loop {
                let vector = [random(), random(), random()].map(|x| (x % 512) as i32 - 256);
                let squared_length = vector.iter().map(|x| x * x).sum::<i32>();
                if squared_length > 0 && squared_length <= 65536 {
                    break (vector, squared_length);
                }
            };
            let length = (vector.1 as f32).sqrt();
            let normalized = vector.0[0] as f32 / length;
            // The original table generator emitted six digits after the decimal.
            *gradient = ((normalized as f64 * 1_000_000.0).round() / 1_000_000.0) as f32;
        }
        let mut permutation = [0usize; 514];
        for (index, value) in permutation[..256].iter_mut().enumerate() {
            *value = index;
        }
        // Preserve the original generator's even-index shuffle, including 256.
        for index in (2..257).step_by(2).rev() {
            permutation.swap(index, (random() % 256) as usize);
        }
        for index in 0..258 {
            permutation[256 + index] = permutation[index];
        }
        std::array::from_fn(|index| gradients[(permutation[permutation[index] + 16] + 16) % 256])
    })
}

impl NoiseEffect {
    /// D3DX's texture evaluator keeps shader arithmetic in double precision,
    /// converting only at the noise primitive boundary and texture output.
    pub fn film_texture_value(&self, uv: [f32; 2]) -> f32 {
        let coordinate =
            uv[0] as f64 * self.granularity[0] as f64 + uv[1] as f64 * self.granularity[1] as f64;
        let noise = scalar_noise(coordinate as f32) as f64;
        ((noise + 1.0) * 0.5 * (self.maximum as f64 - self.minimum as f64) + self.minimum as f64)
            as f32
    }
}
impl NoiseEffect {
    /// A8R8G8B8 noise texture, represented by its equal R/G/B byte. The original
    /// texture has alpha=255. Sampling positions and ordered dither match
    /// D3DXFillTextureTX (verified for the complete 1280x720 CO_01 texture).
    pub fn film_texture(&self, width: u32, height: u32) -> Vec<u8> {
        const DITHER: [[u8; 4]; 4] = [[0, 8, 2, 10], [6, 14, 4, 12], [3, 11, 1, 9], [5, 13, 7, 15]];
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    ((x as f64 + 0.5) / width as f64) as f32,
                    ((y as f64 + 0.5) / height as f64) as f32,
                ];
                let value = self.film_texture_value(uv);
                let dither = 1.0 - (DITHER[(y & 3) as usize][(x & 3) as usize] as f32 + 0.5) / 16.0;
                pixels.push((value * 255.0 + dither).clamp(0.0, 255.0) as u8);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn effect() -> NoiseEffect {
        NoiseEffect {
            name: vec![],
            subtype: 1,
            opacity: 1.0,
            minimum: 0.8,
            maximum: 1.0,
            granularity: [500.0, 5.0],
            attachment_flag: true,
            first_index: 0,
            first_layer: vec![],
            second_index: 0,
            second_layer: vec![],
            phase: [0.0; 2],
        }
    }
    #[test]
    fn original_d3dx_scalar_noise_observations() {
        // Numeric oracle observations, not a copied permutation/gradient table.
        for (x, expected) in [
            (0.03125, -0.014_651_85_f32),
            (0.09375, -0.049_466_677),
            (0.21875, -0.125_999_3),
            (0.53125, -0.219_924_51),
            (0.96875, -0.015_353_993),
        ] {
            assert_eq!(scalar_noise(x), expected, "{x}");
        }
    }
    #[test]
    fn phase_uses_two_unsigned_rng_values_and_zero_delta_still_changes_phase() {
        let mut effect = effect();
        let mut random = [u32::MAX, 0].into_iter();
        effect.update_phase(|| random.next().unwrap());
        assert_eq!(effect.phase, [1.0, 0.0]);
        effect.update_phase(|| 1 << 31);
        assert_eq!(effect.phase, [0.5, 0.5]);
    }
    #[test]
    fn native_texture_oracle_complete_1280_720() {
        let pixels = effect().film_texture(1280, 720);
        let hash = pixels.iter().fold(14695981039346656037u64, |h, v| {
            (h ^ *v as u64).wrapping_mul(1099511628211)
        });
        assert_eq!(hash, 0x2069_33c9_e20f_b849);
    }
}

#[derive(Debug)]
pub enum NoiseStepError {
    Session(crate::SessionError),
    NotNoise {
        pc: usize,
    },
    Parameters {
        pc: usize,
        error: advhd_script::native_noise::NoiseParameterError,
    },
    UnsupportedParameters {
        pc: usize,
        operands: Vec<u8>,
    },
}
impl crate::NativeScriptVm<'_, '_> {
    /// Effects live independently of the scene's graphic-layer map. Opcode 37
    /// clears a graphic layer; opcode 5C is the effect's own named removal.
    pub fn step_noise(
        &mut self,
        effects: &mut NamedEffects,
        mut decode: impl FnMut(&[u8]) -> Vec<u16>,
    ) -> Result<crate::ScriptStepOutcome, NoiseStepError> {
        self.validate_callback_instruction()
            .map_err(NoiseStepError::Session)?;
        if self.pending_text.is_some()
            || self.pending_window.is_some()
            || self.pending_capture.is_some()
            || self.transition_wait_blocks_dispatch()
            || self.timer_wait_blocks_dispatch()
            || self.animation_wait_blocks_dispatch()
            || self.pna_wait_blocks_dispatch()
        {
            return self.step(|_| None).map_err(NoiseStepError::Session);
        }
        let pc = self.control.pc;
        let index = self
            .control
            .program
            .index(pc)
            .map_err(|e| NoiseStepError::Session(crate::SessionError::Control(e)))?;
        let instruction = self.control.program.instructions[index];
        match instruction.opcode {
            0x56 => {
                let parameters = NoiseParameters::parse(instruction.operands)
                    .map_err(|error| NoiseStepError::Parameters { pc, error })?;
                let unsupported = || NoiseStepError::UnsupportedParameters {
                    pc,
                    operands: instruction.operands.to_vec(),
                };
                let name = decode(parameters.name);
                let effect = match parameters.kind {
                    0 => NamedEffect::Rain(RainEffect::new(
                        RainConfig::from_parameters(parameters).ok_or_else(unsupported)?,
                        decode(parameters.first_layer),
                        &mut effects.random,
                    )),
                    5 => NamedEffect::Noise(
                        NoiseEffect::from_parameters(parameters, &mut decode)
                            .map_err(|_| unsupported())?,
                    ),
                    _ => return Err(unsupported()),
                };
                effects.effects.insert(name, effect);
            }
            0x5c => {
                let name = advhd_script::native_noise::parse_noise_remove(instruction.operands)
                    .map_err(|error| NoiseStepError::Parameters { pc, error })?;
                effects.effects.remove(&decode(name));
            }
            _ => return Err(NoiseStepError::NotNoise { pc }),
        }
        self.control.pc = instruction.next_pc;
        Ok(crate::ScriptStepOutcome::Control(
            crate::StepOutcome::Advanced {
                from: pc,
                to: instruction.next_pc,
                opcode: instruction.opcode,
            },
        ))
    }
}
/// Sample a generated grayscale noise texture with native normalized CLAMP /
/// LINEAR semantics. `uv` is the already-fracted noise coordinate from
/// `sample_coordinates`; clamping happens after applying the texel-center bias.
pub fn sample_film_texture(pixels: &[u8], dimensions: [u32; 2], uv: [f32; 2]) -> f32 {
    let [width, height] = dimensions;
    let x = (uv[0] * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (uv[1] * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let ix = x as u32;
    let iy = y as u32;
    let nx = (ix + 1).min(width - 1);
    let ny = (iy + 1).min(height - 1);
    let sample = |px, py| pixels[(py * width + px) as usize] as f32 / 255.0;
    let top = sample(ix, iy) + (sample(nx, iy) - sample(ix, iy)) * (x - ix as f32);
    let bottom = sample(ix, ny) + (sample(nx, ny) - sample(ix, ny)) * (x - ix as f32);
    top + (bottom - top) * (y - iy as f32)
}

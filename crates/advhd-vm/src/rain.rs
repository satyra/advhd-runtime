//! Particle state used by AdvHD 1.9.9.10's kind-0 named effect.

use advhd_script::native_noise::NoiseParameters;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct RainConfig {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub opacity: f32,
    pub rgb: [f32; 3],
    pub first_height: f32,
    pub radius: f32,
    pub count: usize,
}

impl RainConfig {
    pub fn from_parameters(p: NoiseParameters<'_>) -> Option<Self> {
        if p.kind != 0
            || p.subtype <= 0
            || p.position != [0.0, 0.0, -10.0]
            || p.rotation != [0.0, 15.0, 0.0]
            || p.unused_vector != [1.0; 3]
            || p.base_value != 0.0
            || p.kind_option != 1
            || p.minimum != 0.0
            || p.maximum != 0.0
            || p.granularity != [0.0; 2]
            || p.attachment_flag != 1
            || p.first_index != 0
            || p.second_index != 0
            || p.first_layer != p.second_layer
            || p.first_layer.is_empty()
            || !p
                .first_layer
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
            || !p.resource.is_empty()
            || p.transition_seconds != 0.0
            || !p.opacity.is_finite()
        {
            return None;
        }
        let [dx, dy, dz] = std::array::from_fn(|i| p.rotation[i] - p.position[i]);
        let radius = (dx * dx + dy * dy + dz * dz).sqrt();
        let multiplier = (radius / 10.0) * radius / 10.0;
        Some(Self {
            eye: p.rotation,
            target: p.position,
            opacity: p.opacity,
            rgb: p.unused_vector,
            first_height: radius * 1.25,
            radius,
            count: ((multiplier * f32::from(p.subtype)) as usize).min(5000),
        })
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct RainParticle {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    acceleration: [f32; 3],
    pub yaw_pitch_roll: [f32; 3],
    pub scale: f32,
    grounded: Option<(u32, u32)>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RainEffect {
    pub config: RainConfig,
    pub particles: Vec<RainParticle>,
    pub layer: Vec<u16>,
}

impl RainEffect {
    pub fn new(config: RainConfig, layer: Vec<u16>, random: &mut RainRandom) -> Self {
        let particles = (0..config.count)
            .map(|_| RainParticle::new(config, true, &mut || random.next_word()))
            .collect();
        Self {
            config,
            particles,
            layer,
        }
    }

    pub fn advance(&mut self, milliseconds: u32, random: &mut RainRandom) {
        for particle in &mut self.particles {
            particle.advance(self.config, f64::from(milliseconds), &mut || {
                random.next_word()
            });
        }
    }

    /// Native 498BF0 searches layer names in draw order. A missing literal
    /// attachment is rendered at the scene's separate index −1 draw pass.
    pub fn attachment<'a>(&self, order: &'a [Vec<u16>]) -> Option<&'a [u16]> {
        order.iter().map(Vec::as_slice).find(|name| {
            name.windows(self.layer.len())
                .any(|part| part == self.layer)
        })
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RainRandom {
    #[serde(with = "random_words")]
    words: [u32; 624],
    cursor: usize,
}

mod random_words {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(words: &[u32; 624], serializer: S) -> Result<S::Ok, S::Error> {
        words.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u32; 624], D::Error> {
        let words = Vec::<u32>::deserialize(deserializer)?;
        words.try_into().map_err(|words: Vec<u32>| {
            serde::de::Error::invalid_length(words.len(), &"624 MT19937 state words")
        })
    }
}

impl Default for RainRandom {
    fn default() -> Self {
        // Native 4DCC50 uses this seed when the global stream is uninitialized.
        let mut words = [0u32; 624];
        words[0] = 5489;
        for index in 1..words.len() {
            let previous = words[index - 1];
            words[index] = (previous ^ (previous >> 30))
                .wrapping_mul(1812433253)
                .wrapping_add(index as u32);
        }
        Self { words, cursor: 624 }
    }
}

impl RainRandom {
    fn next_word(&mut self) -> u32 {
        if self.cursor == self.words.len() {
            for index in 0..self.words.len() {
                let combined =
                    (self.words[index] & 0x80000000) | (self.words[(index + 1) % 624] & 0x7fffffff);
                self.words[index] = self.words[(index + 397) % 624]
                    ^ (combined >> 1)
                    ^ (0x9908b0df * (combined & 1));
            }
            self.cursor = 0;
        }
        let mut word = self.words[self.cursor];
        self.cursor += 1;
        word ^= word >> 11;
        word ^= (word << 7) & 0x9d2c5680;
        word ^= (word << 15) & 0xefc60000;
        word ^ (word >> 18)
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn durable_random_state_continues_across_twist_and_particle_updates() {
        let mut random = RainRandom::default();
        for _ in 0..617 {
            random.next_word();
        }
        let encoded = bincode::serialize(&random).unwrap();
        let mut restored: RainRandom = bincode::deserialize(&encoded).unwrap();
        for _ in 0..1400 {
            assert_eq!(random.next_word(), restored.next_word());
        }
        let config = RainConfig {
            eye: [0.0, 15.0, 0.0],
            target: [0.0, 0.0, -10.0],
            opacity: 0.5,
            rgb: [1.0; 3],
            first_height: 10.0,
            radius: 8.0,
            count: 5,
        };
        let mut effect = RainEffect::new(config, vec![65], &mut random);
        let mut restored_effect: RainEffect =
            bincode::deserialize(&bincode::serialize(&effect).unwrap()).unwrap();
        restored = bincode::deserialize(&bincode::serialize(&random).unwrap()).unwrap();
        for delta in [16, 20, 300, 1500, 3500, 16] {
            effect.advance(delta, &mut random);
            restored_effect.advance(delta, &mut restored);
            assert_eq!(
                bincode::serialize(&effect).unwrap(),
                bincode::serialize(&restored_effect).unwrap()
            );
            assert_eq!(
                bincode::serialize(&random).unwrap(),
                bincode::serialize(&restored).unwrap()
            );
        }
    }
}

fn unit(random: &mut impl FnMut() -> u32) -> f32 {
    (f64::from(random()) / 4_294_967_296.0) as f32
}

impl RainParticle {
    pub fn new(config: RainConfig, prewarm: bool, random: &mut impl FnMut() -> u32) -> Self {
        let offset = |raw: u32| ((f64::from(raw) / 4_294_967_296.0 - 0.5) as f32) * config.radius;
        let z = offset(random());
        let y = config.first_height * unit(random) + config.first_height;
        let x = offset(random());
        let mut position = [x, y, z];
        let speed = |value: f32| (-0.2_f32 - -0.1_f32) * value + -0.1_f32;
        let velocity = [0.0, speed(unit(random)), 0.0];
        let az = unit(random) * 0.05 * 0.01;
        let ay = speed(unit(random)) * 0.01;
        let ax = unit(random) * 0.05 * 0.01;
        if prewarm {
            let time = unit(random) * (config.first_height / velocity[1]).abs();
            for (p, v) in position.iter_mut().zip(velocity) {
                *p += v * time;
            }
        }
        let roll = unit(random) * 0.01 + 0.01;
        let pitch = unit(random) * 0.01;
        let yaw = unit(random) * 0.01;
        let scale = unit(random) * f32::from_bits(0x3dccccd0) + 1.0;
        Self {
            position,
            velocity,
            acceleration: [ax, ay, az],
            yaw_pitch_roll: [yaw, pitch, roll],
            scale,
            grounded: None,
        }
    }

    pub fn advance(&mut self, config: RainConfig, elapsed: f64, random: &mut impl FnMut() -> u32) {
        if let Some((age, duration)) = self.grounded {
            let age = age + 1;
            if age > duration {
                *self = Self::new(config, false, random);
                self.position[1] = config.first_height;
            } else {
                self.scale = age as f32 * 0.01;
                self.grounded = Some((age, duration));
            }
            return;
        }

        for ((position, velocity), acceleration) in self
            .position
            .iter_mut()
            .zip(&mut self.velocity)
            .zip(self.acceleration)
        {
            *position += (f64::from(*velocity) * elapsed) as f32;
            *velocity += (f64::from(acceleration) * elapsed) as f32;
        }
        if self.position[1] < 0.0 {
            self.position[1] = 0.01;
            self.scale = 0.0;
            self.yaw_pitch_roll = [0.0; 3];
            self.grounded = Some((0, (unit(random) * 2.0) as u32));
        }
    }

    pub fn opacity(&self, config: RainConfig) -> f32 {
        if self.grounded.is_some() {
            return 0.0;
        }
        let angle =
            (config.first_height - self.position[1]) * std::f32::consts::PI / config.first_height;
        angle.sin().max(0.0) * config.opacity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_prewarm_and_ground_lifecycle() {
        let config = RainConfig {
            eye: [0.0, 15.0, 0.0],
            target: [0.0, 0.0, -10.0],
            opacity: 0.8,
            rgb: [1.0; 3],
            first_height: 22.534695,
            radius: 18.027756,
            count: 650,
        };
        let inputs = [
            0, 0x40000000, 0x80000000, 0xc0000000, 0xffffffff, 0x12345678, 0x9abcdef0, 0xf0abcdef,
        ];
        let mut inputs = inputs.into_iter().cycle();
        let mut random = || inputs.next().unwrap();
        let mut particle = RainParticle::new(config, true, &mut random);
        assert_eq!(particle.position[1], 6.983019);
        assert_eq!(particle.velocity[1], -0.17500001);
        assert_eq!(particle.scale, 1.075);
        assert_eq!((particle.opacity(config) * 255.0).round() as u8, 0xa9);
        for elapsed in [1.0, 30.0, 30.0] {
            particle.advance(config, elapsed, &mut random);
        }
        assert_eq!(particle.position[1], 0.01);
        assert_eq!(particle.opacity(config), 0.0);
        assert_eq!(particle.grounded, Some((0, 2)));
        particle.advance(config, 30.0, &mut random);
        assert_eq!(particle.grounded, Some((1, 2)));
    }

    #[test]
    fn missing_rain_attachment_uses_scene_pass() {
        let config = RainConfig {
            eye: [0.0, 15.0, 0.0],
            target: [0.0, 0.0, -10.0],
            opacity: 0.8,
            rgb: [1.0; 3],
            first_height: 22.534695,
            radius: 18.027756,
            count: 1,
        };
        let wide = |name: &str| name.encode_utf16().collect::<Vec<_>>();
        let effect = RainEffect::new(config, wide("picture00"), &mut RainRandom::default());
        let order = [wide("bg01"), wide("st01")];
        assert!(effect.attachment(&order).is_none());
        let order = [wide("bg01"), wide("picture00_bg"), wide("picture00")];
        assert_eq!(effect.attachment(&order), Some(order[1].as_slice()));
    }
}

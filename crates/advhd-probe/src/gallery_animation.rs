//! The default menu_gallery.lua CG/BGM tab transition (3.12 and 3.11).
//!
//! Both slide flags are false in the original chunk. Content fades in/out in
//! GalleryPageEff, while the old title is hidden immediately and the new title
//! fades in. GalleryBase itself is not faded. The caller supplies the duration
//! obtained from the original `300 * getEffectRate()` expression.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryTabFade {
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GalleryFadeSample {
    pub old_content_alpha: f32,
    pub new_content_alpha: f32,
    pub old_title_alpha: f32,
    pub new_title_alpha: f32,
    pub input_enabled: bool,
}

impl GalleryTabFade {
    pub fn from_effect_rate(effect_rate: f64) -> Self {
        Self {
            duration_ms: (300.0 * effect_rate).round() as u32,
        }
    }

    /// Sample the curve-zero opacity tracks. Input remains blocked until the
    /// host commits completion (the original polls isEffect then clears
    /// MenuInf.PageEffect), so `input_enabled` means completion can be committed.
    pub fn sample(self, elapsed_ms: u32) -> GalleryFadeSample {
        let complete = elapsed_ms >= self.duration_ms;
        let progress = if complete {
            1.0
        } else {
            elapsed_ms as f32 / self.duration_ms as f32
        };
        GalleryFadeSample {
            old_content_alpha: 1.0 - progress,
            new_content_alpha: progress,
            old_title_alpha: 0.0,
            new_title_alpha: progress,
            input_enabled: complete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_title_disappears_before_the_content_fade() {
        let fade = GalleryTabFade { duration_ms: 300 };
        assert_eq!(
            fade.sample(0),
            GalleryFadeSample {
                old_content_alpha: 1.0,
                new_content_alpha: 0.0,
                old_title_alpha: 0.0,
                new_title_alpha: 0.0,
                input_enabled: false,
            }
        );
        let midpoint = fade.sample(150);
        assert_eq!(midpoint.old_content_alpha, 0.5);
        assert_eq!(midpoint.new_content_alpha, 0.5);
        assert_eq!(midpoint.new_title_alpha, 0.5);
        assert!(!midpoint.input_enabled);
        assert!(!fade.sample(299).input_enabled);
        assert_eq!(fade.sample(300), fade.sample(1000));
        assert!(fade.sample(300).input_enabled);
    }

    #[test]
    fn omitted_transition_is_immediately_complete() {
        let sample = GalleryTabFade { duration_ms: 0 }.sample(0);
        assert_eq!(sample.old_content_alpha, 0.0);
        assert_eq!(sample.new_content_alpha, 1.0);
        assert_eq!(sample.new_title_alpha, 1.0);
        assert!(sample.input_enabled);
    }

    #[test]
    fn original_menu_duration_is_scaled_once() {
        assert_eq!(GalleryTabFade::from_effect_rate(1.0).duration_ms, 300);
        assert_eq!(GalleryTabFade::from_effect_rate(0.5).duration_ms, 150);
        assert_eq!(GalleryTabFade::from_effect_rate(0.33).duration_ms, 99);
        assert_eq!(GalleryTabFade::from_effect_rate(0.0).duration_ms, 0);
    }
}

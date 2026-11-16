//! CPU still-frame reference for the development probe. No platform APIs.
//! Signed scale and planar rotation with native point/linear texture sampling.

thread_local! {
    static PREPARING_DISCARDED_FRAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run the ordinary lazy renderer for decoding, validation and filter preparation.
/// Its unpublished pixels cannot escape this scope. Capture/transition sources and
/// published boundaries must use the ordinary renderer instead.
pub fn prepare_discarded_frame(render: &dyn Fn() -> Frame) {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            PREPARING_DISCARDED_FRAME.with(|mode| mode.set(self.0));
        }
    }
    let _reset = Reset(PREPARING_DISCARDED_FRAME.with(|mode| mode.replace(true)));
    drop(render());
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha 0xAARRGGBB pixels in top-to-bottom order.
    pub argb: Vec<i32>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum CapturedTransition {
    Mosaic,
    RadialBlur,
    RotationTrail,
    ReverseRotationTrail,
    VerticalCrop,
    HorizontalCrop,
    ReverseVerticalCrop,
    ReverseHorizontalCrop,
    HorizontalSlide,
    ReverseHorizontalSlide,
    VerticalSlide,
    DiagonalStripeWipe,
    ReverseDiagonalStripeWipe,
    StaggeredVerticalWipe,
    ReverseStaggeredVerticalWipe,
    StaggeredHorizontalWipe,
    ReverseStaggeredHorizontalWipe,
    RolledWave,
    TileReveal,
    AdditiveFlash,
    RadialShatter,
    ZoomOutCapture,
    ZoomInTarget,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum MaskedTransition {
    Fade,
    ZoomTarget,
    ZoomCapture,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LayerTransform {
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub z_degrees: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LayerPaint {
    pub linear_sampling: bool,
    pub color: [f32; 4],
    pub additive: bool,
    pub source_rect: Option<[f32; 4]>,
}

type Image = advhd_image::DecodedImage;
type Mask<'a> = Option<(&'a Image, [f32; 2])>;
type FilteredMask<'a> = Option<(&'a Image, [f32; 2], [f32; 2])>;

#[derive(Default)]
// Keep one filtered layer across frames, before applying its secondary mask.
pub(crate) struct LayerFilterCache(Option<(FilterKey, Vec<u8>)>);

struct FilterKey {
    image: std::rc::Weak<Image>,
    viewport: [u32; 2],
    transform: LayerTransform,
    paint: LayerPaint,
    effects: Vec<advhd_vm::LayerEffect>,
}

// Reuse horizontal f32 intermediates without rounding before the vertical blend.
struct AxisLinearRows {
    columns: Vec<(usize, usize, f32)>,
    indices: [usize; 2],
    rows: [Vec<[f32; 4]>; 2],
}

impl AxisLinearRows {
    fn new(coordinates: &[f32], width: usize) -> Self {
        Self {
            columns: coordinates
                .iter()
                .map(|&sx| {
                    let x0 = (sx.floor() as usize).min(width - 1);
                    (x0, (x0 + 1).min(width - 1), sx.fract())
                })
                .collect(),
            indices: [usize::MAX; 2],
            rows: std::array::from_fn(|_| vec![[0.0; 4]; coordinates.len()]),
        }
    }

    fn prepare(&mut self, rgba: &[u8], width: usize, y0: usize, y1: usize) -> [usize; 2] {
        let mut slots = [0; 2];
        for (n, index) in [y0, y1].into_iter().enumerate() {
            let slot = if let Some(slot) = self.indices.iter().position(|&cached| cached == index) {
                slot
            } else {
                let slot = if n == 0 {
                    usize::from(self.indices[0] == y1)
                } else {
                    1 - slots[0]
                };
                let row = &rgba[index * width * 4..(index + 1) * width * 4];
                for (output, &(x0, x1, fx)) in self.rows[slot].iter_mut().zip(&self.columns) {
                    *output = std::array::from_fn(|channel| {
                        let a = f32::from(row[x0 * 4 + channel]);
                        let b = f32::from(row[x1 * 4 + channel]);
                        a + (b - a) * fx
                    });
                }
                self.indices[slot] = index;
                slot
            };
            slots[n] = slot;
        }
        slots
    }
}

fn shatter_motion(
    [x, y]: [f32; 2],
    [cx, cy]: [f32; 2],
    [columns, rows]: [f32; 2],
    progress: f32,
) -> ([f32; 2], f32) {
    let [dx, dy] = [x - cx, y - cy];
    let q = (progress - 0.5 * dx.hypot(dy) / cx.hypot(cy)).max(0.0);
    ([dx * q * columns, dy * q * rows], q)
}

fn transition_tile_size(width: u32, height: u32) -> u32 {
    let (mut tile, mut remainder) = (width, height);
    while remainder != 0 {
        (tile, remainder) = (remainder, tile % remainder);
    }
    while tile != 0 && tile < 64 {
        tile *= 2;
    }
    assert!(
        tile != 0
            && tile <= width
            && tile <= height
            && width.is_multiple_of(tile)
            && height.is_multiple_of(tile),
        "unsupported tiled transition layout: {width}x{height}, tile={tile}"
    );
    tile
}

fn shatter_triangle(
    source: [[f32; 2]; 3],
    [cx, cy]: [f32; 2],
    ([ox, oy], q): ([f32; 2], f32),
    yaw: f32,
) -> [[f32; 2]; 3] {
    let (sin, cos) = (yaw * 0.5).sin_cos();
    let scale = 1.0 + 0.5 * q;
    source.map(|[x, y]| {
        let [x, y] = [x + ox - cx, y + oy - cy];
        [
            cx + (x * cos + y * sin) * yaw.cos() * scale,
            cy + (-x * sin + y * cos) * scale,
        ]
    })
}

impl Frame {
    pub(crate) fn rain(&mut self, effect: &advhd_vm::rain::RainEffect) {
        let config = effect.config;
        let forward = std::array::from_fn::<_, 3, _>(|i| config.target[i] - config.eye[i]);
        let length = forward.iter().map(|v| v * v).sum::<f32>().sqrt();
        let [_, fy, fz] = forward.map(|v| v / length);
        let right = fz.signum();
        let up = [0.0, right * fz, -right * fy];
        let lens = (f32::from_bits(0x3f32b8c2) * 0.5).tan().recip();
        let width = self.width as f32;
        let height = self.height as f32;
        let project = |p: [f32; 3]| {
            let y = p[1] - config.eye[1];
            let z = p[2] - config.eye[2];
            let depth = y * fy + z * fz;
            [
                p[0] * right * lens * width / height,
                (y * up[1] + z * up[2]) * lens,
                depth,
            ]
        };

        for particle in &effect.particles {
            let alpha = (particle.opacity(config).clamp(0.0, 1.0) * 255.0).round() / 255.0;
            if alpha == 0.0 {
                continue;
            }
            let [yaw, pitch, roll] = particle.yaw_pitch_roll;
            let (sy, cy) = yaw.sin_cos();
            let (sp, cp) = pitch.sin_cos();
            let (sr, cr) = roll.sin_cos();
            let offset = [-sr * cy + cr * sp * sy, cr * cp, sr * sy + cr * sp * cy]
                .map(|component| component * particle.scale * 0.5);
            let mut a = project(std::array::from_fn(|i| particle.position[i] - offset[i]));
            let mut b = project(std::array::from_fn(|i| particle.position[i] + offset[i]));
            let near = 0.001;
            if a[2] < near && b[2] < near {
                continue;
            }
            if a[2] < near {
                let t = (near - a[2]) / (b[2] - a[2]);
                a = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            }
            if b[2] < near {
                let t = (near - b[2]) / (a[2] - b[2]);
                b = std::array::from_fn(|i| b[i] + (a[i] - b[i]) * t);
            }
            let canvas = |p: [f32; 3]| {
                [
                    (p[0] / p[2] + 1.0) * width * 0.5,
                    (1.0 - p[1] / p[2]) * height * 0.5,
                ]
            };
            self.rain_line(canvas(a), canvas(b), alpha, config.rgb);
        }
    }

    fn rain_line(&mut self, a: [f32; 2], b: [f32; 2], alpha: f32, rgb: [f32; 3]) {
        let steep = (b[1] - a[1]).abs() > (b[0] - a[0]).abs();
        let major = usize::from(steep);
        let minor = 1 - major;
        let [a, b] = if a[major] <= b[major] { [a, b] } else { [b, a] };
        let extent = [self.width, self.height];
        let first = (a[major].floor() as i32).max(0);
        let last = (b[major].floor() as i32).min(extent[major] as i32 - 1);
        let span = b[major] - a[major];
        for index in first..=last {
            let sample = index as f32 + 0.5;
            let t = if span > 0.0 {
                ((sample - a[major]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let value = a[minor] + (b[minor] - a[minor]) * t - 0.5;
            let base = value.floor();
            let fraction = value - base;
            let length = (b[major].min(index as f32 + 1.0) - a[major].max(index as f32)).max(0.0);
            for (step, weight) in [(0, 1.0 - fraction), (1, fraction)] {
                let neighbor = base as i32 + step;
                if !(0..extent[minor] as i32).contains(&neighbor) {
                    continue;
                }
                let [x, y] = if steep {
                    [neighbor, index]
                } else {
                    [index, neighbor]
                };
                let pixel = &mut self.argb[y as usize * self.width as usize + x as usize];
                let opacity = alpha * weight * length;
                let dst = unpack_rgb(*pixel);
                *pixel = pack_rgb(std::array::from_fn(|i| {
                    dst[i] * (1.0 - opacity) + rgb[i] * 255.0 * opacity
                }));
            }
        }
    }

    /// Scale the current scene about the center of its logical canvas.
    pub(crate) fn zoomed(&self, scale: f32) -> Self {
        if scale == 1.0 {
            return self.clone();
        }
        let mut output = Self::black(self.width, self.height);
        let width = self.width as usize;
        let cx = self.width as f32 * 0.5;
        let cy = self.height as f32 * 0.5;
        for (y, row) in output.argb.chunks_exact_mut(width).enumerate() {
            let source_y = (cy + (y as f32 + 0.5 - cy) / scale) as usize;
            for (x, pixel) in row.iter_mut().enumerate() {
                let source_x = (cx + (x as f32 + 0.5 - cx) / scale) as usize;
                *pixel = self.argb[source_y * width + source_x];
            }
        }
        output
    }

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

    pub(crate) fn shake(self, effect: Option<advhd_vm::SceneShakeFrame>) -> Self {
        use advhd_vm::SceneShakeFrame;
        match effect {
            Some(SceneShakeFrame::Transform { offset, scale }) => {
                self.shake_transform(offset, scale)
            }
            Some(SceneShakeFrame::RadialBlur { extent }) => {
                self.radial_blur_blend(&self, 1.0, extent)
            }
            None => self,
        }
    }

    fn shake_transform(&self, offset: [f32; 2], scale: [f32; 2]) -> Self {
        if scale == [1.0; 2] {
            return self.shifted(offset);
        }
        let mut frame = Self::black(self.width, self.height);
        for (y, row) in frame.argb.chunks_exact_mut(self.width as usize).enumerate() {
            let sy = (y as f32 + 0.5 - offset[1]) / scale[1] - 0.5;
            for (x, pixel) in row.iter_mut().enumerate() {
                let sx = (x as f32 + 0.5 - offset[0]) / scale[0] - 0.5;
                *pixel = pack_rgb(self.bilinear_rgb(sx, sy));
            }
        }
        frame
    }

    pub fn compose_transition(
        &self,
        next: &Self,
        effect: CapturedTransition,
        progress: f32,
    ) -> Self {
        assert_eq!((self.width, self.height), (next.width, next.height));
        match effect {
            CapturedTransition::Mosaic => self.mosaic_transition(next, progress),
            CapturedTransition::RadialBlur => self.radial_blur_transition(next, progress),
            CapturedTransition::RotationTrail => {
                self.rotation_trail_transition(next, progress, false)
            }
            CapturedTransition::ReverseRotationTrail => {
                self.rotation_trail_transition(next, progress, true)
            }
            CapturedTransition::VerticalCrop => {
                self.vertical_crop_transition(next, progress, false)
            }
            CapturedTransition::HorizontalCrop => {
                self.horizontal_crop_transition(next, progress, true)
            }
            CapturedTransition::ReverseVerticalCrop => {
                self.vertical_crop_transition(next, progress, true)
            }
            CapturedTransition::ReverseHorizontalCrop => {
                self.horizontal_crop_transition(next, progress, false)
            }
            CapturedTransition::HorizontalSlide => {
                self.slide_transition(next, progress, false, 1.0)
            }
            CapturedTransition::ReverseHorizontalSlide => {
                self.slide_transition(next, progress, false, -1.0)
            }
            CapturedTransition::VerticalSlide => self.slide_transition(next, progress, true, 1.0),
            CapturedTransition::DiagonalStripeWipe => {
                self.diagonal_stripe_wipe(next, progress, false)
            }
            CapturedTransition::ReverseDiagonalStripeWipe => {
                self.diagonal_stripe_wipe(next, progress, true)
            }
            CapturedTransition::StaggeredVerticalWipe => {
                self.staggered_vertical_wipe(next, progress, false)
            }
            CapturedTransition::ReverseStaggeredVerticalWipe => {
                self.staggered_vertical_wipe(next, progress, true)
            }
            CapturedTransition::StaggeredHorizontalWipe => {
                self.staggered_horizontal_wipe(next, progress, false)
            }
            CapturedTransition::ReverseStaggeredHorizontalWipe => {
                self.staggered_horizontal_wipe(next, progress, true)
            }
            CapturedTransition::RolledWave => self.rolled_wave_transition(next, progress),
            CapturedTransition::TileReveal => self.tile_reveal(next, progress),
            CapturedTransition::AdditiveFlash => self.additive_flash(next, progress),
            CapturedTransition::RadialShatter => self.radial_shatter(next, progress),
            CapturedTransition::ZoomOutCapture => {
                let capture = self.zoomed(1.0 + 9.0 * progress);
                let mut frame = next.clone();
                for (pixel, old) in frame.argb.iter_mut().zip(capture.argb) {
                    *pixel = pack_rgb(blend_rgb(unpack_rgb(old), unpack_rgb(*pixel), progress));
                }
                frame
            }
            CapturedTransition::ZoomInTarget => {
                let target = next.zoomed(1.0 + 9.0 * (1.0 - progress));
                let mut frame = self.clone();
                for (pixel, new) in frame.argb.iter_mut().zip(target.argb) {
                    *pixel = pack_rgb(blend_rgb(unpack_rgb(*pixel), unpack_rgb(new), progress));
                }
                frame
            }
        }
    }

    fn additive_flash(&self, next: &Self, progress: f32) -> Self {
        let (base, overlay, alpha) = if progress < 0.5 {
            (self, next, progress * 2.0)
        } else {
            (next, self, 2.0 - progress * 2.0)
        };
        let mut frame = base.clone();
        for (pixel, &added) in frame.argb.iter_mut().zip(&overlay.argb) {
            let rgb = unpack_rgb(*pixel);
            let add = unpack_rgb(added);
            *pixel = pack_rgb(std::array::from_fn(|i| rgb[i] + add[i] * alpha));
        }
        frame
    }

    fn radial_shatter(&self, next: &Self, progress: f32) -> Self {
        let tile = transition_tile_size(self.width, self.height);
        if progress <= 0.0 {
            return self.clone();
        }
        if progress >= 1.0 {
            return next.clone();
        }
        let sub = tile / 2;
        let center = [self.width as f32 / 2.0, self.height as f32 / 2.0];
        let grid = [(self.width / tile) as f32, (self.height / tile) as f32];
        let mut frame = next.clone();
        for row in 0..self.height / tile {
            for column in 0..self.width / tile {
                for [dx, dy] in [[0, 0], [sub, 0], [0, sub], [sub, sub]] {
                    let [left, top] = [(column * tile + dx) as f32, (row * tile + dy) as f32];
                    let [right, bottom] = [left + sub as f32, top + sub as f32];
                    let first = [[left, top], [right, top], [left, bottom]];
                    let second = [[right, top], [right, bottom], [left, bottom]];
                    let first_motion = shatter_motion(first[1], center, grid, progress);
                    let second_motion = shatter_motion(second[1], center, grid, progress);
                    let yaw = std::f32::consts::TAU * second_motion.1;
                    for (source, motion, yaw) in
                        [(first, first_motion, yaw), (second, second_motion, -yaw)]
                    {
                        let dest = shatter_triangle(source, center, motion, yaw);
                        frame.draw_transition_triangle(self, source, dest, 1.0 - motion.1);
                    }
                }
            }
        }
        frame
    }

    fn draw_transition_triangle(
        &mut self,
        capture: &Self,
        source: [[f32; 2]; 3],
        dest: [[f32; 2]; 3],
        opacity: f32,
    ) {
        let edge = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        };
        let area = edge(dest[0], dest[1], dest[2]);
        if area.abs() < f32::EPSILON {
            return;
        }
        let bounds = |axis: usize, size: u32| {
            let values = dest.map(|point| point[axis]);
            let min = values.into_iter().reduce(f32::min).unwrap();
            let max = values.into_iter().reduce(f32::max).unwrap();
            min.floor().max(0.0) as u32..(max.ceil() as u32).min(size)
        };
        let edges = [(1, 2), (2, 0), (0, 1)];
        for y in bounds(1, self.height) {
            for x in bounds(0, self.width) {
                let point = [x as f32 + 0.5, y as f32 + 0.5];
                let weights = edges.map(|(a, b)| edge(dest[a], dest[b], point) / area);
                if weights.iter().zip(edges).any(|(&weight, (a, b))| {
                    let [from, to] = if area > 0.0 { [a, b] } else { [b, a] };
                    let [ax, ay] = dest[from];
                    let [bx, by] = dest[to];
                    weight < 0.0 || (weight == 0.0 && !(by < ay || (by == ay && bx > ax)))
                }) {
                    continue;
                }
                let sample = |axis| {
                    weights
                        .iter()
                        .zip(source)
                        .map(|(weight, vertex)| weight * vertex[axis])
                        .sum::<f32>()
                        - 0.5
                };
                let pixel = &mut self.argb[(y * self.width + x) as usize];
                let rgb = capture.bilinear_rgb(sample(0), sample(1));
                *pixel = pack_rgb(blend_rgb(unpack_rgb(*pixel), rgb, opacity));
            }
        }
    }

    fn diagonal_stripe_wipe(&self, next: &Self, progress: f32, reverse: bool) -> Self {
        // Reference canvases use the original logical scale of one.
        let period = 16;
        let revealed = (period as f32 * progress) as usize;
        let width = self.width as usize;
        let mut frame = next.clone();
        for (y, row) in frame.argb.chunks_exact_mut(width).enumerate() {
            let phase = if reverse { self.height as usize - y } else { y };
            for (x, pixel) in row.iter_mut().enumerate() {
                if (x + phase) % period >= revealed {
                    *pixel = self.argb[y * width + x];
                }
            }
        }
        frame
    }

    /// Effects 9 and 10 uncover the target from opposite sides of each stripe.
    fn staggered_vertical_wipe(&self, next: &Self, progress: f32, reverse: bool) -> Self {
        let mut frame = next.clone();
        let width = self.width as usize;
        let stripe = 16;
        let count = width.div_ceil(stripe);
        let step = ((count + stripe - 1) as f64 * f64::from(progress)) as usize;
        for i in 0..count {
            let start = i * stripe;
            let end = ((i + 1) * stripe).min(width);
            let index = if reverse { count - 1 - i } else { i };
            let uncovered = step.saturating_sub(index).min(end - start);
            let (left, right) = if reverse {
                (start, end - uncovered)
            } else {
                (start + uncovered, end)
            };
            if left < right {
                for y in 0..self.height as usize {
                    let pixels = y * width + left..y * width + right;
                    frame.argb[pixels.clone()].copy_from_slice(&self.argb[pixels]);
                }
            }
        }
        frame
    }

    /// Effects 7/8 reveal opposite ends of the row strips in opposite order.
    fn staggered_horizontal_wipe(&self, next: &Self, progress: f32, reverse: bool) -> Self {
        let mut frame = next.clone();
        let width = self.width as usize;
        let height = self.height as usize;
        let stripe = 16;
        let count = height.div_ceil(stripe);
        let step = ((count + stripe - 1) as f64 * f64::from(progress)) as usize;
        for i in 0..count {
            let start = i * stripe;
            let end = ((i + 1) * stripe).min(height);
            let index = if reverse { count - 1 - i } else { i };
            let uncovered = step.saturating_sub(index).min(end - start);
            let pixels = if reverse {
                start * width..(end - uncovered) * width
            } else {
                (start + uncovered) * width..end * width
            };
            frame.argb[pixels.clone()].copy_from_slice(&self.argb[pixels]);
        }
        frame
    }

    /// Effect 23 reveals growing, translucent squares from the new target.
    fn tile_reveal(&self, next: &Self, progress: f32) -> Self {
        let tile = transition_tile_size(self.width, self.height) as usize;
        let mut frame = self.clone();
        let width = self.width as usize;
        let height = self.height as usize;
        let step = (f64::from(progress) * tile as f64) as usize;
        for row in 0..height / tile {
            for column in 0..width / tile {
                let size = (step + row + column).min(tile);
                let alpha = size as f32 / tile as f32;
                let left = column * tile;
                for y in row * tile..row * tile + size {
                    let offset = y * width + left;
                    for (old, new) in frame.argb[offset..offset + size]
                        .iter_mut()
                        .zip(&next.argb[offset..offset + size])
                    {
                        *old = pack_rgb(blend_rgb(unpack_rgb(*old), unpack_rgb(*new), alpha));
                    }
                }
            }
        }
        frame
    }

    /// Effect 32 blends, rolls vertically, then applies bltBasic P15.
    fn rolled_wave_transition(&self, next: &Self, progress: f32) -> Self {
        let mut blend = self.clone();
        for (pixel, new) in blend.argb.iter_mut().zip(&next.argb) {
            *pixel = pack_rgb(blend_rgb(unpack_rgb(*pixel), unpack_rgb(*new), progress));
        }
        let height = self.height as f32;
        let width = self.width as usize;
        if progress < 0.9 {
            let phase = (f64::from(progress) * 1000.0) as u32 % 100;
            let roll = phase as f32 * height / 100.0;
            let mut rolled = blend.clone();
            for (y, row) in rolled.argb.chunks_exact_mut(width).enumerate() {
                let sy = (y as f32 + roll).rem_euclid(height);
                for (x, pixel) in row.iter_mut().enumerate() {
                    *pixel = pack_rgb(blend.bilinear_rgb(x as f32, sy));
                }
            }
            blend = rolled;
        }
        let q = progress * 2.0;
        let amplitude = q.min(2.0 - q) * 0.25 * self.width as f32;
        let frequency = (1.0 + height / 15.0) * std::f32::consts::TAU / height;
        let mut frame = blend.clone();
        for (y, row) in frame.argb.chunks_exact_mut(width).enumerate() {
            let offset = ((y as f32 + 0.5) * frequency + progress).sin() * amplitude;
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = pack_rgb(blend.bilinear_rgb(x as f32 + offset, y as f32));
            }
        }
        frame
    }

    /// Effects 11, 13 and 14 draw an unshifted capture before the sliding pair.
    fn slide_transition(&self, next: &Self, progress: f32, vertical: bool, direction: f32) -> Self {
        let mut frame = self.clone();
        let extent = if vertical { self.height } else { self.width } as f32;
        let offset = direction * progress * extent;
        for (y, row) in frame.argb.chunks_exact_mut(self.width as usize).enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let coordinate = if vertical { y } else { x } as f32 - offset;
                let (source, shifted) = if coordinate + 0.5 < 0.0 {
                    (next, coordinate + extent)
                } else if coordinate + 0.5 >= extent {
                    (next, coordinate - extent)
                } else {
                    (self, coordinate)
                };
                let [sx, sy] = if vertical {
                    [x as f32, shifted]
                } else {
                    [shifted, y as f32]
                };
                *pixel = pack_rgb(blend_rgb(
                    unpack_rgb(*pixel),
                    source.bilinear_rgb(sx, sy),
                    progress,
                ));
            }
        }
        frame
    }

    fn crop_source<'a>(
        &'a self,
        next: &'a Self,
        progress: f32,
        from_end: bool,
    ) -> (&'a Self, [f32; 2]) {
        let q = progress * 2.0;
        let half_pi = std::f64::consts::FRAC_PI_2;
        match (from_end, q <= 1.0) {
            (false, true) => (self, [0.0, (f64::from(1.0 - q) * half_pi).sin() as f32]),
            (false, false) => (
                next,
                [
                    (1.0 + (f64::from(2.0 - q) * half_pi - half_pi).sin()) as f32,
                    1.0,
                ],
            ),
            (true, true) => (self, [(f64::from(q) * half_pi).sin() as f32, 1.0]),
            (true, false) => (
                next,
                [0.0, (1.0 + (f64::from(q - 2.0) * half_pi).sin()) as f32],
            ),
        }
    }

    /// Effects 36 and 37 draw the quad with a changing vertical UV range.
    fn vertical_crop_transition(&self, next: &Self, progress: f32, from_end: bool) -> Self {
        let (source, [top, bottom]) = self.crop_source(next, progress, from_end);
        let mut frame = Self::black(self.width, self.height);
        let width = self.width as usize;
        let height = self.height as f32;
        for (y, row) in frame.argb.chunks_exact_mut(width).enumerate() {
            let sample = top * height + (y as f32 + 0.5) * (bottom - top) - 0.5;
            let sample = sample.clamp(0.0, height - 1.0);
            let first = sample as usize * width;
            let second = (sample as usize + 1).min(self.height as usize - 1) * width;
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = pack_rgb(blend_rgb(
                    unpack_rgb(source.argb[first + x]),
                    unpack_rgb(source.argb[second + x]),
                    sample.fract(),
                ));
            }
        }
        frame
    }

    /// Effects 38 and 39 draw the quad with a changing horizontal UV range.
    fn horizontal_crop_transition(&self, next: &Self, progress: f32, from_end: bool) -> Self {
        let (source, [left, right]) = self.crop_source(next, progress, from_end);
        let mut frame = Self::black(self.width, self.height);
        let width = self.width as usize;
        let samples: Vec<_> = (0..width)
            .map(|x| {
                (left * width as f32 + (x as f32 + 0.5) * (right - left) - 0.5)
                    .clamp(0.0, width as f32 - 1.0)
            })
            .collect();
        for (row, source_row) in frame
            .argb
            .chunks_exact_mut(width)
            .zip(source.argb.chunks_exact(width))
        {
            for (pixel, &sample) in row.iter_mut().zip(&samples) {
                let first = sample as usize;
                *pixel = pack_rgb(blend_rgb(
                    unpack_rgb(source_row[first]),
                    unpack_rgb(source_row[(first + 1).min(width - 1)]),
                    sample.fract(),
                ));
            }
        }
        frame
    }

    /// Effect 25 blends the captured old scene before applying bltBasic P12.
    fn mosaic_transition(&self, next: &Self, progress: f32) -> Self {
        let p = f64::from(progress);
        let phase = std::f64::consts::FRAC_PI_2 * (1.0 - 2.0 * p);
        let extent = if p < 0.5 {
            phase.sin()
        } else {
            1.0 + (std::f64::consts::PI * (p - 1.0)).sin()
        } * 32.0;
        let extent = extent as f32 as u32;
        let rows = extent + extent % 2;
        let columns = (rows as f32 * (self.width as f32 / self.height as f32)) as u32;
        let new_alpha = ((1.0 - (std::f64::consts::PI * p).cos()) * 0.5) as f32;
        let blended = Self {
            width: self.width,
            height: self.height,
            argb: self
                .argb
                .iter()
                .zip(&next.argb)
                .map(|(&old, &new)| {
                    pack_rgb(blend_rgb(unpack_rgb(old), unpack_rgb(new), new_alpha))
                })
                .collect(),
        };
        let axis = |length: u32, cells: u32| {
            let size = length as f32;
            (0..length)
                .map(|index| {
                    if cells == 0 {
                        return 0.0;
                    }
                    let cells = cells as f32;
                    let uv = (cells * index as f32 / size + 0.5 / size).floor() / cells;
                    uv * size - 0.5
                })
                .collect::<Vec<_>>()
        };
        let mut frame = Self::black(self.width, self.height);
        let xs = axis(self.width, columns);
        let ys = axis(self.height, rows);
        for (row, y) in frame.argb.chunks_exact_mut(self.width as usize).zip(ys) {
            for (pixel, &x) in row.iter_mut().zip(&xs) {
                *pixel = pack_rgb(blended.bilinear_rgb(x, y));
            }
        }
        frame
    }

    /// Effect 28 draws the old scene, then P14's radially sampled target.
    fn radial_blur_transition(&self, next: &Self, progress: f32) -> Self {
        if progress == 0.0 {
            return self.clone();
        }
        self.radial_blur_blend(next, progress, 1.0 - progress)
    }

    fn radial_blur_blend(&self, next: &Self, progress: f32, extent: f32) -> Self {
        let width = self.width as usize;
        let cx = (self.width as f32 - 1.0) * 0.5;
        let cy = (self.height as f32 - 1.0) * 0.5;
        let scales = std::array::from_fn::<_, 15, _>(|i| 1.0 + extent * i as f32 / 14.0);
        let mut frame = self.clone();
        for (y, row) in frame.argb.chunks_exact_mut(width).enumerate() {
            let ys = scales.map(|scale| cy + (y as f32 - cy) * scale);
            for (x, pixel) in row.iter_mut().enumerate() {
                let mut blurred = [0.0; 3];
                for (scale, y) in scales.into_iter().zip(ys) {
                    let sample = next.bilinear_rgb(cx + (x as f32 - cx) * scale, y);
                    for (total, value) in blurred.iter_mut().zip(sample) {
                        *total += value;
                    }
                }
                *pixel = pack_rgb(blend_rgb(
                    unpack_rgb(*pixel),
                    blurred.map(|v| v / 15.0),
                    progress,
                ));
            }
        }
        frame
    }

    /// Effects 30 and 31 overlay the same target from opposite angles.
    fn rotation_trail_transition(&self, next: &Self, progress: f32, reverse: bool) -> Self {
        if progress == 0.0 {
            return self.clone();
        }
        if progress == 1.0 {
            return next.clone();
        }
        let rgba = next
            .argb
            .iter()
            .flat_map(|pixel| {
                let [a, r, g, b] = pixel.to_be_bytes();
                [r, g, b, a]
            })
            .collect::<Vec<_>>();
        let mut frame = self.clone();
        for angle in -15..=0 {
            frame.standard_transformed(
                [next.width, next.height],
                &rgba,
                LayerTransform {
                    position: [0.0; 2],
                    scale: [1.0; 2],
                    z_degrees: (if reverse { -angle } else { angle }) as f32,
                },
                LayerPaint {
                    linear_sampling: false,
                    color: [1.0, 1.0, 1.0, progress],
                    additive: false,
                    source_rect: None,
                },
                &[],
                None,
            );
        }
        frame
    }

    fn bilinear_rgb(&self, x: f32, y: f32) -> [f32; 3] {
        let width = self.width as usize;
        let height = self.height as usize;
        let x = x.clamp(0.0, (width - 1) as f32);
        let y = y.clamp(0.0, (height - 1) as f32);
        let x0 = x as usize;
        let y0 = y as usize;
        let x1 = (x0 + 1).min(width - 1);
        let y1 = (y0 + 1).min(height - 1);
        let top = blend_rgb(
            unpack_rgb(self.argb[y0 * width + x0]),
            unpack_rgb(self.argb[y0 * width + x1]),
            x.fract(),
        );
        let bottom = blend_rgb(
            unpack_rgb(self.argb[y1 * width + x0]),
            unpack_rgb(self.argb[y1 * width + x1]),
            x.fract(),
        );
        blend_rgb(top, bottom, y.fract())
    }

    pub fn compose_masked_transition(
        &self,
        next: &Self,
        mask_red: &[u8],
        effect: MaskedTransition,
        progress: f32,
    ) -> Self {
        let mut frame = self.masked_transition(next, mask_red, progress);
        let (source, weight, scale) = match effect {
            MaskedTransition::Fade => return frame,
            MaskedTransition::ZoomTarget => (next, progress, 1.0 + 9.0 * (1.0 - progress)),
            MaskedTransition::ZoomCapture => (self, 1.0 - progress, 1.0 + 9.0 * progress),
        };
        let overlay = source.zoomed(scale);
        for (base, pixel) in frame.argb.iter_mut().zip(overlay.argb) {
            *base = pack_rgb(blend_rgb(unpack_rgb(*base), unpack_rgb(pixel), weight));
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
        self.composite_effects(rgba, effects, None);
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
            LayerPaint {
                linear_sampling: false,
                color,
                additive: false,
                source_rect: None,
            },
            effects,
            None,
        );
    }

    pub(crate) fn standard_transformed(
        &mut self,
        size: [u32; 2],
        rgba: &[u8],
        transform: LayerTransform,
        paint: LayerPaint,
        effects: &[advhd_vm::LayerEffect],
        mask: Mask<'_>,
    ) {
        self.draw_layer::<true, true>((size, rgba), transform, paint, effects, mask, None);
    }

    pub(crate) fn standard_cached(
        &mut self,
        image: &std::rc::Rc<Image>,
        transform: LayerTransform,
        paint: LayerPaint,
        effects: &[advhd_vm::LayerEffect],
        mask: Mask<'_>,
        cache: &mut LayerFilterCache,
    ) {
        self.draw_layer::<true, true>(
            ([image.width(), image.height()], image.rgba()),
            transform,
            paint,
            effects,
            mask,
            Some((image, cache)),
        );
    }

    fn draw_layer<const CLIP_BOUNDS: bool, const FAST_TRANSLATION: bool>(
        &mut self,
        source: ([u32; 2], &[u8]),
        transform: LayerTransform,
        paint: LayerPaint,
        effects: &[advhd_vm::LayerEffect],
        mask: Mask<'_>,
        cache: Option<(&std::rc::Rc<Image>, &mut LayerFilterCache)>,
    ) {
        self.draw_layer_impl::<CLIP_BOUNDS, FAST_TRANSLATION, true>(
            source, transform, paint, effects, mask, cache,
        );
    }

    fn draw_layer_impl<
        const CLIP_BOUNDS: bool,
        const FAST_TRANSLATION: bool,
        const EXACT_FAST_PATHS: bool,
    >(
        &mut self,
        (size, rgba): ([u32; 2], &[u8]),
        transform: LayerTransform,
        paint: LayerPaint,
        effects: &[advhd_vm::LayerEffect],
        mask: Mask<'_>,
        cache: Option<(&std::rc::Rc<Image>, &mut LayerFilterCache)>,
    ) {
        self.draw_layer_rows::<CLIP_BOUNDS, FAST_TRANSLATION, EXACT_FAST_PATHS, true>(
            (size, rgba),
            transform,
            paint,
            effects,
            mask,
            cache,
        );
    }

    fn draw_layer_rows<
        const CLIP_BOUNDS: bool,
        const FAST_TRANSLATION: bool,
        const EXACT_FAST_PATHS: bool,
        const ROW_REUSE: bool,
    >(
        &mut self,
        (size, rgba): ([u32; 2], &[u8]),
        transform: LayerTransform,
        paint: LayerPaint,
        effects: &[advhd_vm::LayerEffect],
        mask: Mask<'_>,
        cache: Option<(&std::rc::Rc<Image>, &mut LayerFilterCache)>,
    ) {
        let preparing = PREPARING_DISCARDED_FRAME.with(std::cell::Cell::get);
        let LayerPaint {
            linear_sampling,
            color,
            additive,
            source_rect,
        } = paint;
        let LayerTransform {
            position,
            scale,
            z_degrees,
        } = transform;
        // Axis-aligned P0/P1/P6 sampling is backed by original GPU fixtures.
        // Preserve the prior rotated pixel/coverage path until its hardware
        // subpixel rasterization has an independent joint pixel reference.
        let native_axis_sampling = z_degrees == 0.0;
        let linear_sampling = linear_sampling && native_axis_sampling;
        let [w, h] = size;
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len() as u64, u64::from(w) * u64::from(h) * 4);
        assert!(position.iter().all(|v| v.is_finite()));
        assert!(scale.iter().all(|v| v.is_finite()));
        // Native 48B560 passes signed scale to D3DXMatrixScaling with CULL_NONE.
        // A zero axis has no area; negative axes mirror the sampled image.
        if scale.contains(&0.0) {
            return;
        }
        assert!(color.iter().all(|value| value.is_finite()));
        assert!(z_degrees.is_finite());
        // Integral translation at unit scale maps complete source rows directly.
        // Keep the generic inverse sampler available as the pixel reference.
        // Within this range all half-pixel coordinates in that sampler are exact.
        if !preparing
            && FAST_TRANSLATION
            && scale == [1.0; 2]
            && z_degrees == 0.0
            && position
                .iter()
                .all(|v| v.fract() == 0.0 && v.abs() <= 1_048_576.0)
            && [w, h, self.width, self.height]
                .into_iter()
                .all(|v| v <= 1_048_576)
            && color == [1.0; 4]
            && !additive
            && source_rect.is_none()
            && effects.is_empty()
            && mask.is_none()
        {
            self.draw_translated(size, rgba, position.map(|v| v as i64));
            return;
        }
        let left = position[0] + w as f32 * 0.5 * (1.0 - scale[0]);
        let top = position[1] + h as f32 * 0.5 * (1.0 - scale[1]);
        let centre = [w as f32 * 0.5, h as f32 * 0.5];
        // Native 48B647 multiplies degrees by this f32 radians coefficient.
        let (sin, cos) = (z_degrees * f32::from_bits(0x3c8efa35)).sin_cos();
        let corners = [
            [0.0, 0.0],
            [w as f32, 0.0],
            [0.0, h as f32],
            [w as f32, h as f32],
        ]
        .map(|[sx, sy]| {
            let [dx, dy] = [sx - centre[0], sy - centre[1]];
            [
                position[0] + centre[0] + scale[0] * (cos * dx + sin * dy),
                position[1] + centre[1] + scale[1] * (-sin * dx + cos * dy),
            ]
        });
        let x0 = corners
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min)
            .floor()
            .clamp(0.0, self.width as f32) as u32;
        let x1 = corners
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .clamp(0.0, self.width as f32) as u32;
        let y0 = corners
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
            .floor()
            .clamp(0.0, self.height as f32) as u32;
        let y1 = corners
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .clamp(0.0, self.height as f32) as u32;
        let (x0, x1, y0, y1) = if CLIP_BOUNDS {
            (x0, x1, y0, y1)
        } else {
            (0, self.width, 0, self.height)
        };
        let postprocess = effects
            .iter()
            .any(|effect| *effect != advhd_vm::LayerEffect::Monochrome);
        assert!(
            !additive || (!postprocess && mask.is_none()),
            "additive draw with a mask or postprocessing is unverified"
        );

        // These draws have no persistent raster state. Keep the same validation,
        // lazy image preparation and additive diagnostics, then omit only pixels.
        if preparing && !postprocess {
            return;
        }
        // The generic alpha-zero blend only forces destination alpha to 255.
        // A canvas already opaque everywhere therefore remains byte-identical;
        // nonopaque externally supplied frames must still take the normal path.
        if EXACT_FAST_PATHS
            && color[3] == 0.0
            && !postprocess
            && self.argb.iter().all(|&pixel| pixel as u32 >> 24 == 255)
        {
            return;
        }
        let [mask_target_width, mask_target_height] = if postprocess {
            [self.width, self.height]
        } else {
            size
        };
        let mask = mask.map(|(image, offset)| {
            let mask_width = image.width() as f32;
            let mask_height = image.height() as f32;
            let fits = image.width() <= mask_target_width && image.height() <= mask_target_height;
            // Native 4C4D44/4C4E3A choose the sign for both axes together.
            let sign = if fits { -1.0 } else { 1.0 };
            let scale = [
                (mask_target_width as f32 / mask_width).min(1.0),
                (mask_target_height as f32 / mask_height).min(1.0),
            ];
            let shift = [
                sign * offset[0] / mask_width,
                sign * offset[1] / mask_height,
            ];
            (image, scale, shift)
        });
        let cache = cache.filter(|_| postprocess);
        if let Some((image, (key, pixels))) = cache
            .as_ref()
            .and_then(|(image, cache)| cache.0.as_ref().map(|entry| (image, entry)))
        {
            if key.image.as_ptr() == std::rc::Rc::as_ptr(image)
                && key.viewport == [self.width, self.height]
                && key.transform == transform
                && key.paint == paint
                && key.effects == effects
            {
                if !preparing {
                    self.blend_filtered(pixels, mask);
                }
                return;
            }
        }
        let mut target = if postprocess {
            vec![0; self.argb.len() * 4]
        } else {
            Vec::new()
        };
        let unrotated_x: Vec<_> = if z_degrees == 0.0 {
            (x0..x1).map(|x| (x as f32 - left) / scale[0]).collect()
        } else {
            Vec::new()
        };
        let tint = (!postprocess && color != [1.0; 4]).then(|| {
            color.map(|gain| {
                std::array::from_fn::<_, 256, _>(|value| (value as f32 * gain).round() as u8)
            })
        });
        let destination_x0 = x0;
        let mut linear_rows =
            (ROW_REUSE && EXACT_FAST_PATHS && linear_sampling && scale[1].abs() >= 1.0)
                .then(|| AxisLinearRows::new(&unrotated_x, w as usize));
        for y in y0..y1 {
            let unrotated_y = (y as f32 - top) / scale[1];
            let prepared_rows = linear_rows.as_mut().map(|rows| {
                let source_y0 = (unrotated_y.floor() as usize).min(h as usize - 1);
                let source_y1 = (source_y0 + 1).min(h as usize - 1);
                rows.prepare(rgba, w as usize, source_y0, source_y1)
            });
            for x in x0..x1 {
                let (sx, sy) = if z_degrees == 0.0 {
                    (unrotated_x[(x - x0) as usize], unrotated_y)
                } else {
                    let dx = (x as f32 + 0.5 - position[0] - centre[0]) / scale[0];
                    let dy = (y as f32 + 0.5 - position[1] - centre[1]) / scale[1];
                    (
                        (centre[0] + cos * dx - sin * dy).floor(),
                        (centre[1] + sin * dx + cos * dy).floor(),
                    )
                };
                let (sx, sy) = if native_axis_sampling {
                    // Coverage is independent from CLAMP texture addressing.
                    let [a, _, _, b] = corners;
                    if !(a[0].min(b[0])..a[0].max(b[0])).contains(&(x as f32))
                        || !(a[1].min(b[1])..a[1].max(b[1])).contains(&(y as f32))
                    {
                        continue;
                    }
                    if linear_sampling {
                        (sx, sy)
                    } else {
                        (
                            (sx + 0.5).floor().clamp(0.0, w as f32 - 1.0),
                            (sy + 0.5).floor().clamp(0.0, h as f32 - 1.0),
                        )
                    }
                } else {
                    if !(0.0..w as f32).contains(&sx) || !(0.0..h as f32).contains(&sy) {
                        continue;
                    }
                    (sx, sy)
                };
                if let Some([left, top, width, height]) = source_rect {
                    if !(left..left + width).contains(&(sx + 0.5))
                        || !(top..top + height).contains(&(sy + 0.5))
                    {
                        continue;
                    }
                }
                let interpolated;
                let src = if linear_sampling {
                    // bltBasic P1/P6 add half a texel before LINEAR/CLAMP sampling.
                    // D3D9 raster centers are integral; sx/sy index texel centers.
                    let x0 = (sx.floor() as usize).min(w as usize - 1);
                    let y0 = (sy.floor() as usize).min(h as usize - 1);
                    let x1 = (x0 + 1).min(w as usize - 1);
                    let y1 = (y0 + 1).min(h as usize - 1);
                    let fx = sx.fract();
                    let fy = sy.fract();
                    if EXACT_FAST_PATHS && fx == 0.0 && fy == 0.0 {
                        // u8 values and their differences are exactly representable
                        // in f32. Both zero-weight interpolations return this texel
                        // exactly, including CLAMP edges and signed zero fractions.
                        &rgba[((y0 * w as usize + x0) * 4)..][..4]
                    } else if let (Some(rows), Some([a, b])) = (&linear_rows, prepared_rows) {
                        let column = (x - destination_x0) as usize;
                        let upper = rows.rows[a][column];
                        let lower = rows.rows[b][column];
                        interpolated = std::array::from_fn::<_, 4, _>(|channel| {
                            (upper[channel] + (lower[channel] - upper[channel]) * fy).round() as u8
                        });
                        &interpolated[..]
                    } else {
                        interpolated = std::array::from_fn::<_, 4, _>(|channel| {
                            let at = |x, y| f32::from(rgba[(y * w as usize + x) * 4 + channel]);
                            let a = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
                            let b = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
                            (a + (b - a) * fy).round() as u8
                        });
                        &interpolated[..]
                    }
                } else {
                    &rgba[((sy as usize * w as usize + sx as usize) * 4)..][..4]
                };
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
                if let Some(tint) = &tint {
                    for (value, channel) in sample.iter_mut().zip(tint) {
                        *value = channel[usize::from(*value)];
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
                if a == 0 {
                    *dst |= 0xff000000u32.cast_signed();
                    continue;
                }
                if a == 255 && !additive {
                    *dst = i32::from_be_bytes([255, sample[0], sample[1], sample[2]]);
                    continue;
                }
                let old = *dst as u32;
                let mut result = 0xff000000;
                for (channel, shift) in [(0, 16), (1, 8), (2, 0)] {
                    let dst = (old >> shift) & 255;
                    let dst_weight = if additive { 255 } else { 255 - a };
                    let mixed =
                        ((u32::from(sample[channel]) * a + dst * dst_weight + 127) / 255).min(255);
                    result |= mixed << shift;
                }
                *dst = result as i32;
            }
        }
        if postprocess {
            let filtered = self.filter_layer(target, effects);
            if !preparing {
                self.blend_filtered(&filtered, mask);
            }
            if let Some((image, cache)) = cache {
                cache.0 = Some((
                    FilterKey {
                        image: std::rc::Rc::downgrade(image),
                        viewport: [self.width, self.height],
                        transform,
                        paint,
                        effects: effects.to_vec(),
                    },
                    filtered,
                ));
            }
        }
    }

    fn draw_translated(&mut self, [w, h]: [u32; 2], rgba: &[u8], [dx, dy]: [i64; 2]) {
        let x0 = dx.max(0);
        let x1 = (dx + i64::from(w)).min(i64::from(self.width));
        if x0 >= x1 {
            return;
        }
        let count = (x1 - x0) as usize;
        for y in dy.max(0)..(dy + i64::from(h)).min(i64::from(self.height)) {
            let source = (((y - dy) * i64::from(w) + x0 - dx) * 4) as usize;
            let destination = (y * i64::from(self.width) + x0) as usize;
            let src = &rgba[source..source + count * 4];
            let dst = &mut self.argb[destination..destination + count];
            for (sample, pixel) in src.as_chunks::<4>().0.iter().zip(dst) {
                let a = u32::from(sample[3]);
                if a == 255 {
                    *pixel = i32::from_be_bytes([255, sample[0], sample[1], sample[2]]);
                } else if a == 0 {
                    *pixel |= 0xff000000u32.cast_signed();
                } else {
                    let old = *pixel as u32;
                    let mix = |channel: usize, shift: u32| {
                        (u32::from(sample[channel]) * a + ((old >> shift) & 255) * (255 - a) + 127)
                            / 255
                    };
                    *pixel = (0xff000000 | mix(0, 16) << 16 | mix(1, 8) << 8 | mix(2, 0)) as i32;
                }
            }
        }
    }

    fn composite_effects(
        &mut self,
        source: Vec<u8>,
        effects: &[advhd_vm::LayerEffect],
        mask: FilteredMask<'_>,
    ) {
        let source = self.filter_layer(source, effects);
        self.blend_filtered(&source, mask);
    }

    fn filter_layer(&self, mut source: Vec<u8>, effects: &[advhd_vm::LayerEffect]) -> Vec<u8> {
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
                LayerEffect::BloomSquare => {
                    crate::blur::bloom_square_rgba8(
                        &source,
                        &mut destination,
                        [self.width, self.height],
                    );
                    std::mem::swap(&mut source, &mut destination);
                    continue;
                }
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
                LayerEffect::Inverse => {
                    for [red, green, blue, alpha] in source.as_chunks_mut::<4>().0 {
                        *red = alpha.saturating_sub(*red);
                        *green = alpha.saturating_sub(*green);
                        *blue = alpha.saturating_sub(*blue);
                    }
                    continue;
                }
                LayerEffect::PositionMap => {
                    for pixel in source.as_chunks_mut::<4>().0 {
                        // The 2D layer pipeline binds its current target to the
                        // position sampler as well as the color sampler.
                        let gray = ((u16::from(pixel[2]) + 1) / 3) as u8;
                        pixel[..3].fill(gray);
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
        source
    }

    fn blend_filtered(&mut self, source: &[u8], mask: FilteredMask<'_>) {
        // 4D9B31–4D9C60 passes the filtered target and mask to 4C4A80.
        let width = self.width as usize;
        for (index, (dst, sample)) in self
            .argb
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
            .enumerate()
        {
            let old = *dst as u32;
            let mut alpha = u32::from(sample[3]);
            if let Some((image, scale, shift)) = mask {
                let u = (index % width) as f32 + 0.5;
                let v = (index / width) as f32 + 0.5;
                let red = sample_mask_red(
                    image,
                    u / self.width as f32 * scale[0] + shift[0],
                    v / self.height as f32 * scale[1] + shift[1],
                );
                alpha = (alpha as f32 * red / 255.0).round() as u32;
            }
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

fn unpack_rgb(pixel: i32) -> [f32; 3] {
    let [_, red, green, blue] = pixel.to_be_bytes();
    [red, green, blue].map(f32::from)
}

fn pack_rgb(rgb: [f32; 3]) -> i32 {
    let [red, green, blue] = rgb.map(|v| v.round() as u8);
    i32::from_be_bytes([255, red, green, blue])
}

fn blend_rgb(a: [f32; 3], b: [f32; 3], weight: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight)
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
    fn original_shader_sampling_matches_native_gpu_pixels() {
        let rgba: Vec<u8> = (0..8)
            .flat_map(|y| {
                (0..16).flat_map(move |x| {
                    [
                        ((x * 8 + y * 8) % 256) as u8,
                        ((x * 8 + y * 16) % 256) as u8,
                        ((x * 16 + y * 8) % 256) as u8,
                        255,
                    ]
                })
            })
            .collect();
        for line in include_str!("../../../tests/compatibility/ws2-layer-sampling-evidence.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let (parameters, expected) = line.split_once(" | ").unwrap();
            let values: Vec<f32> = parameters
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            let mut frame = Frame::black(16, 8);
            frame.standard_transformed(
                [16, 8],
                &rgba,
                LayerTransform {
                    position: [values[1], values[2]],
                    scale: [values[3], values[4]],
                    z_degrees: 0.0,
                },
                LayerPaint {
                    linear_sampling: values[0] != 0.0,
                    color: [1.0; 4],
                    additive: values[0] == 6.0,
                    source_rect: None,
                },
                &[],
                None,
            );
            let expected: Vec<i32> = expected
                .split_whitespace()
                .map(|v| (0xff000000 | u32::from_str_radix(v, 16).unwrap()) as i32)
                .collect();
            assert_eq!(frame.argb, expected, "native GPU case {parameters}");
        }
    }

    #[test]
    fn axis_linear_matches_reference_matrix_and_random_pixels() {
        fn compare(
            size: [u32; 2],
            rgba: &[u8],
            transform: LayerTransform,
            paint: LayerPaint,
            effects: &[advhd_vm::LayerEffect],
            mask: Mask<'_>,
        ) {
            let mut optimized = Frame::black(37, 19);
            for (i, pixel) in optimized.argb.iter_mut().enumerate() {
                *pixel = (i as u32).wrapping_mul(0x71935743) as i32;
            }
            let mut reference = optimized.clone();
            optimized.draw_layer_impl::<true, false, true>(
                (size, rgba),
                transform,
                paint,
                effects,
                mask,
                None,
            );
            reference.draw_layer_impl::<true, false, false>(
                (size, rgba),
                transform,
                paint,
                effects,
                mask,
                None,
            );
            assert_eq!(
                optimized.argb,
                reference.argb,
                "size={size:?} position={:?} scale={:?} rotation={} effects={effects:?} mask={}",
                transform.position,
                transform.scale,
                transform.z_degrees,
                mask.is_some()
            );
        }
        let size = [256, 3];
        let rgba: Vec<u8> = (0..size[0] * size[1])
            .flat_map(|i| [(i * 73) as u8, (i * 151) as u8, (i * 43) as u8, i as u8])
            .collect();
        let mask: Image = crate::state_codec::decode(
            &crate::state_codec::encode(&(
                3u32,
                2u32,
                vec![
                    0u8, 0, 0, 255, 128, 0, 0, 255, 255, 0, 0, 255, 43, 0, 0, 255, 179, 0, 0, 255,
                    233, 0, 0, 255,
                ],
            ))
            .unwrap(),
        )
        .unwrap();
        let scales = [-2.0, -1.0, -0.3, 0.0, 0.3, 0.5, 1.0, 1.7, 2.0];
        for position in [
            [0., 0.],
            [-128., -1.],
            [-127.5, 0.5],
            [-255.75, 2.25],
            [36.5, 18.5],
            [-300., -30.],
        ] {
            for sx in scales {
                for sy in scales {
                    for color in [[1.; 4], [0.37, 1.5, 0.82, 0.63], [1., 1., 1., 0.]] {
                        for source_rect in [None, Some([0.5, 0.25, 189.75, 2.5])] {
                            for (effects, mask, additive) in [
                                (vec![], None, false),
                                (vec![], None, true),
                                (vec![], Some((&mask, [0.3, -0.6])), false),
                                (
                                    vec![advhd_vm::LayerEffect::Monochrome],
                                    Some((&mask, [-0.1, 0.2])),
                                    false,
                                ),
                                (
                                    vec![advhd_vm::LayerEffect::Inverse],
                                    Some((&mask, [0.0; 2])),
                                    false,
                                ),
                            ] {
                                compare(
                                    size,
                                    &rgba,
                                    LayerTransform {
                                        position,
                                        scale: [sx, sy],
                                        z_degrees: 0.0,
                                    },
                                    LayerPaint {
                                        linear_sampling: true,
                                        color,
                                        source_rect,
                                        additive,
                                    },
                                    &effects,
                                    mask,
                                );
                            }
                        }
                    }
                }
            }
        }
        let mut seed = 0x8173a423u32;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        for case in 0..1024 {
            let size = [1 + random() % 41, 1 + random() % 23];
            let rgba: Vec<u8> = (0..size[0] * size[1] * 4)
                .map(|_| (random() >> 24) as u8)
                .collect();
            let position = std::array::from_fn(|_| (random() % 800) as f32 / 16.0 - 25.0);
            let scale = std::array::from_fn(|_| (random() % 128) as f32 / 32.0 - 2.0);
            let color = std::array::from_fn(|_| (random() % 384) as f32 / 256.0);
            compare(
                size,
                &rgba,
                LayerTransform {
                    position,
                    scale,
                    z_degrees: if case % 8 == 0 { 37.0 } else { 0.0 },
                },
                LayerPaint {
                    linear_sampling: case % 7 != 0,
                    color,
                    additive: case % 2 == 0,
                    source_rect: (case % 3 == 0).then_some([
                        0.25,
                        0.5,
                        size[0] as f32 * 0.8,
                        size[1] as f32 * 0.7,
                    ]),
                },
                &[],
                None,
            );
        }
    }

    #[test]
    fn portable_slot_zero_transform_and_transparent_layers_match_reference() {
        let size = [2560u32, 1440];
        let rgba: Vec<u8> = (0..size[0] * size[1] * 4)
            .map(|i| i.wrapping_mul(73).wrapping_add(i / 237) as u8)
            .collect();
        let transform = LayerTransform {
            position: [-300., -41.708954],
            scale: [1.3; 2],
            z_degrees: 0.,
        };
        for alpha in [1., 0.] {
            for opaque in [true, false] {
                let mut optimized = Frame::black(1280, 720);
                if !opaque {
                    for (i, pixel) in optimized.argb.iter_mut().enumerate() {
                        *pixel = (i as u32).wrapping_mul(0x71935743) as i32;
                    }
                }
                let mut reference = optimized.clone();
                let paint = LayerPaint {
                    linear_sampling: true,
                    color: [1., 1., 1., alpha],
                    additive: false,
                    source_rect: None,
                };
                optimized.draw_layer_impl::<true, false, true>(
                    (size, &rgba),
                    transform,
                    paint,
                    &[],
                    None,
                    None,
                );
                reference.draw_layer_impl::<true, false, false>(
                    (size, &rgba),
                    transform,
                    paint,
                    &[],
                    None,
                    None,
                );
                assert_eq!(
                    optimized.argb, reference.argb,
                    "alpha={alpha} opaque={opaque}"
                );
            }
        }
    }

    #[test]
    #[ignore = "release-only axis LINEAR composition benchmark"]
    fn benchmark_axis_linear() {
        use std::{hint::black_box, time::Instant};
        fn measure<const OPTIMIZED: bool, const ROWS: bool>(
            size: [u32; 2],
            rgba: &[u8],
            transform: LayerTransform,
        ) -> f64 {
            let mut frame = Frame::black(1280, 720);
            let start = Instant::now();
            for _ in 0..8 {
                frame.draw_layer_rows::<true, false, OPTIMIZED, ROWS>(
                    (size, black_box(rgba)),
                    transform,
                    LayerPaint {
                        linear_sampling: true,
                        color: [1.; 4],
                        additive: false,
                        source_rect: None,
                    },
                    &[],
                    None,
                    None,
                );
                black_box(&frame);
            }
            start.elapsed().as_secs_f64() * 1000.0 / 8.0
        }
        for (size, scale, position) in [
            ([2560, 1440], [0.5; 2], [-640., -360.]),
            ([1280, 720], [1.; 2], [0.25, -0.25]),
            ([1280, 720], [1.1; 2], [0.; 2]),
            ([2560, 1440], [1.3; 2], [-300., -41.708954]),
        ] {
            let rgba: Vec<u8> = (0u32..size[0] * size[1] * 4)
                .map(|i| i.wrapping_mul(73) as u8)
                .collect();
            let transform = LayerTransform {
                position,
                scale,
                z_degrees: 0.0,
            };
            let reference = measure::<false, false>(size, &rgba, transform);
            let baseline = measure::<true, false>(size, &rgba, transform);
            let optimized = measure::<true, true>(size, &rgba, transform);
            println!("AXIS_LINEAR_BENCH size={size:?} scale={scale:?} position={position:?} reference_ms={reference:.3} baseline_ms={baseline:.3} optimized_ms={optimized:.3} speedup={:.3}", baseline / optimized);
        }
    }

    #[test]
    fn integral_translation_matches_generic_pixels_for_every_alpha() {
        let size = [256, 3];
        let rgba: Vec<u8> = (0..768u32)
            .flat_map(|i| [(i * 73) as u8, (i * 151) as u8, (i * 43) as u8, i as u8])
            .collect();
        for position in [
            [0.0, 0.0],
            [-123.0, -1.0],
            [127.0, 3.0],
            [0.0, -3.0],
            [-256.0, 0.0],
            [273.0, 0.0],
            [1_048_576.0, 0.0],
            [-1_048_576.0, 0.0],
        ] {
            let transform = LayerTransform {
                position,
                scale: [1.0; 2],
                z_degrees: 0.0,
            };
            let paint = LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: None,
            };
            let mut fast = Frame::black(273, 5);
            for (i, pixel) in fast.argb.iter_mut().enumerate() {
                *pixel = (i as u32).wrapping_mul(0x71935743) as i32;
            }
            let mut reference = fast.clone();
            fast.draw_layer::<true, true>((size, &rgba), transform, paint, &[], None, None);
            reference.draw_layer::<true, false>((size, &rgba), transform, paint, &[], None, None);
            assert_eq!(fast.argb, reference.argb, "position={position:?}");
        }
    }

    /// Run with cargo test -p advhd-probe --release benchmark_integral_translation -- --ignored --nocapture
    #[test]
    #[ignore = "release-only software composition benchmark"]
    fn benchmark_integral_translation() {
        use std::{hint::black_box, time::Instant};
        fn measure<const FAST: bool>(size: [u32; 2], rgba: &[u8], position: [f32; 2]) -> f64 {
            let mut frame = Frame::black(1280, 720);
            let mut samples = Vec::new();
            for _ in 0..11 {
                let start = Instant::now();
                for _ in 0..16 {
                    frame.draw_layer::<true, FAST>(
                        (size, black_box(rgba)),
                        LayerTransform {
                            position,
                            scale: [1.0; 2],
                            z_degrees: 0.0,
                        },
                        LayerPaint {
                            linear_sampling: false,
                            color: [1.0; 4],
                            additive: false,
                            source_rect: None,
                        },
                        &[],
                        None,
                        None,
                    );
                    black_box(&frame.argb);
                }
                samples.push(start.elapsed().as_secs_f64() * 1000.0 / 16.0);
            }
            samples.sort_by(f64::total_cmp);
            samples[samples.len() / 2]
        }
        for (name, size, position, opaque) in [
            ("opaque_background", [1280, 720], [0.0, 0.0], true),
            ("alpha_character", [640, 720], [320.0, 0.0], false),
            ("alpha_icon", [128, 128], [800.0, 80.0], false),
        ] {
            let rgba: Vec<u8> = (0..size[0] * size[1])
                .flat_map(|i| {
                    [
                        (i * 73) as u8,
                        (i * 151) as u8,
                        (i * 43) as u8,
                        if opaque { 255 } else { i as u8 },
                    ]
                })
                .collect();
            let transform = LayerTransform {
                position,
                scale: [1.0; 2],
                z_degrees: 0.0,
            };
            let paint = LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: None,
            };
            let mut reference = Frame::black(1280, 720);
            let mut fast = reference.clone();
            reference.draw_layer::<true, false>((size, &rgba), transform, paint, &[], None, None);
            fast.draw_layer::<true, true>((size, &rgba), transform, paint, &[], None, None);
            assert_eq!(fast.argb, reference.argb);
            let generic = measure::<false>(size, &rgba, position);
            let optimized = measure::<true>(size, &rgba, position);
            println!(
                "{name}: generic={generic:.3} ms optimized={optimized:.3} ms speedup={:.2}x",
                generic / optimized
            );
        }
    }

    #[test]
    fn signed_quad_bounds_match_full_canvas_inverse_sampling() {
        let png = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 96, 96,
            248, 255, 255, 255, 127, 6, 6, 0, 17, 247, 3, 253, 191, 193, 40, 184, 0, 0, 0, 0, 73,
            69, 78, 68, 174, 66, 96, 130,
        ];
        let mask = advhd_image::decode_png_rgba8(&png, Default::default()).unwrap();
        let pixels: Vec<u8> = (0..48).map(|v| (v * 73) as u8).collect();
        for position in [[0., 0.], [-3.5, 2.5], [6.5, -2.5], [0.5, 0.5]] {
            for scale in [
                [1., 1.],
                [-1., 1.],
                [1., -1.],
                [-1.7, -0.3],
                [0., 1.],
                [1., 0.],
            ] {
                for z_degrees in [0., 15., 45., 90., 135., 180., 270.] {
                    for effects in [
                        vec![],
                        vec![advhd_vm::LayerEffect::Monochrome],
                        vec![
                            advhd_vm::LayerEffect::BlurHorizontal,
                            advhd_vm::LayerEffect::BlurVertical,
                        ],
                    ] {
                        for mask in [None, Some((&mask, [0.3, -0.6]))] {
                            let transform = LayerTransform {
                                position,
                                scale,
                                z_degrees,
                            };
                            let paint = LayerPaint {
                                linear_sampling: false,
                                color: [0.7, 0.8, 0.9, 0.6],
                                additive: false,
                                source_rect: None,
                            };
                            let mut clipped = Frame::black(8, 7);
                            let mut reference = clipped.clone();
                            clipped.draw_layer::<true, true>(
                                ([4, 3], &pixels),
                                transform,
                                paint,
                                &effects,
                                mask,
                                None,
                            );
                            reference.draw_layer::<false, false>(
                                ([4, 3], &pixels),
                                transform,
                                paint,
                                &effects,
                                mask,
                                None,
                            );
                            assert_eq!(
                                clipped.argb, reference.argb,
                                "position={position:?} scale={scale:?} roll={z_degrees}"
                            );
                        }
                    }
                }
            }
        }
        let pixels = [255, 0, 0, 255, 0, 255, 0, 255];
        let mut mirrored = Frame::black(2, 1);
        mirrored.standard([2, 1], &pixels, [0.; 2], [-1., 1.], [1.; 4], &[]);
        assert_eq!(mirrored.argb, [0xff00ff00u32 as i32; 2]);
        let mut flat = Frame::black(2, 1);
        flat.standard([2, 1], &pixels, [0.; 2], [0., 1.], [1.; 4], &[]);
        assert_eq!(flat.argb, [0xff000000u32 as i32; 2]);
    }

    #[test]
    fn cropped_child_follows_parent_camera_pivot() {
        let canvas = [1280, 720];
        let scale = [1.05; 2];
        let top_left = |part: [u32; 2], origin| {
            let offset = crate::pna_transform::child_offset(canvas, part, origin, scale, 0.0);
            std::array::from_fn::<_, 2, _>(|axis| {
                offset[axis] + part[axis] as f32 * 0.5 * (1.0 - scale[axis])
            })
        };
        for (actual, original) in [
            (top_left([1306, 734], [-13.0, -7.0]), [-45.65, -25.35]),
            (top_left([400, 180], [100.0, 40.0]), [73.0, 24.0]),
        ] {
            for axis in 0..2 {
                assert!((actual[axis] - original[axis]).abs() < 0.001);
            }
        }
    }

    #[test]
    fn rain_draws_near_the_original_projected_streak() {
        use advhd_vm::rain::{RainConfig, RainEffect, RainParticle};
        let config = RainConfig {
            eye: [0.0, 15.0, 0.0],
            target: [0.0, 0.0, -10.0],
            opacity: 0.8,
            rgb: [1.0; 3],
            first_height: 22.534695,
            radius: 18.027756,
            count: 1,
        };
        let mut samples = [
            0, 0x40000000, 0x80000000, 0xc0000000, 0xffffffff, 0x12345678, 0x9abcdef0, 0xf0abcdef,
        ]
        .into_iter()
        .cycle();
        let particle = RainParticle::new(config, true, &mut || samples.next().unwrap());
        let mut frame = Frame::black(1280, 720);
        frame.rain(&RainEffect {
            config,
            particles: vec![particle],
            layer: vec![],
        });
        let lit: Vec<_> = frame
            .argb
            .iter()
            .enumerate()
            .filter_map(|(index, &pixel)| (pixel & 0xffffff != 0).then_some(index))
            .collect();
        assert!(lit.len() > 20);
        // Original DrawTransform endpoints are (641.50, 64.75) and (638.62, 135.06).
        assert!(lit.iter().all(
            |index| (637..643).contains(&(index % 1280)) && (63..137).contains(&(index / 1280))
        ));
        assert!((63..67).contains(&(lit[0] / 1280)));
        assert!((133..137).contains(&(lit.last().unwrap() / 1280)));
    }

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
    fn masked_zoom_overlays_use_the_native_source_and_opacity() {
        let mut old = Frame::black(2, 1);
        old.argb.fill(i32::from_be_bytes([255, 255, 0, 0]));
        let mut new = Frame::black(2, 1);
        new.argb.fill(i32::from_be_bytes([255, 0, 0, 255]));
        let red = old.argb[0];
        let blue = new.argb[0];
        let purple = i32::from_be_bytes([255, 128, 0, 128]);
        let mask = [0, 255];
        assert_eq!(
            old.compose_masked_transition(&new, &mask, MaskedTransition::ZoomTarget, 0.5)
                .argb,
            [blue, purple]
        );
        assert_eq!(
            old.compose_masked_transition(&new, &mask, MaskedTransition::ZoomCapture, 0.5)
                .argb,
            [purple, red]
        );
    }

    #[test]
    fn whole_scene_combine_and_inverse_apply_in_queue_order() {
        use advhd_vm::LayerEffect::{ColorCombine, Inverse};
        let mut frame = Frame::black(1, 1);
        frame.argb[0] = i32::from_be_bytes([255, 80, 150, 230]);
        frame.scene_effects(&[ColorCombine, Inverse]);
        assert_eq!(frame.argb, [i32::from_be_bytes([255, 95, 0, 0])]);
    }

    #[test]
    fn discarded_frame_preserves_validation_and_skips_unpublished_pixels() {
        let rgba = [170, 85, 40, 255].repeat(1280 * 720);
        let transform = LayerTransform {
            position: [0.0; 2],
            scale: [0.9, 1.0],
            z_degrees: 0.0,
        };
        let paint = LayerPaint {
            linear_sampling: false,
            color: [1.0; 4],
            additive: false,
            source_rect: None,
        };
        let render = || {
            let mut frame = Frame::black(1280, 720);
            frame.standard_transformed([1280, 720], &rgba, transform, paint, &[], None);
            frame
        };
        let started = std::time::Instant::now();
        for _ in 0..8 {
            prepare_discarded_frame(&render);
        }
        let prepared = started.elapsed();
        let started = std::time::Instant::now();
        for _ in 0..8 {
            std::hint::black_box(render());
        }
        eprintln!(
            "discarded-frame 8x1280x720 preparation={prepared:?} full={:?}",
            started.elapsed()
        );
        assert_ne!(render().argb, Frame::black(1280, 720).argb);
        let invalid = LayerTransform {
            scale: [f32::NAN, 1.0],
            ..transform
        };
        let failed = std::panic::catch_unwind(|| {
            prepare_discarded_frame(&|| {
                let mut frame = Frame::black(1280, 720);
                frame.standard_transformed([1280, 720], &rgba, invalid, paint, &[], None);
                frame
            })
        });
        assert!(
            failed.is_err(),
            "quiet frames must still reject invalid draws"
        );
        assert!(!PREPARING_DISCARDED_FRAME.with(std::cell::Cell::get));
    }

    #[test]
    fn discarded_frame_prepares_filters_and_restores_normal_drawing() {
        let png = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 96, 96,
            248, 255, 255, 255, 127, 6, 6, 0, 17, 247, 3, 253, 191, 193, 40, 184, 0, 0, 0, 0, 73,
            69, 78, 68, 174, 66, 96, 130,
        ];
        let image =
            std::rc::Rc::new(advhd_image::decode_png_rgba8(&png, Default::default()).unwrap());
        let transform = LayerTransform {
            position: [0.0; 2],
            scale: [1.0; 2],
            z_degrees: 0.0,
        };
        let paint = LayerPaint {
            linear_sampling: false,
            color: [1.0; 4],
            additive: false,
            source_rect: None,
        };
        let effects = [advhd_vm::LayerEffect::Inverse];
        let prepared = std::cell::RefCell::new(LayerFilterCache::default());
        prepare_discarded_frame(&|| {
            let mut frame = Frame::black(4, 1);
            frame.standard_cached(
                &image,
                transform,
                paint,
                &effects,
                None,
                &mut prepared.borrow_mut(),
            );
            assert_eq!(frame.argb, [0xff000000u32 as i32; 4]);
            frame
        });
        assert!(prepared.borrow().0.is_some());
        let mut after = Frame::black(4, 1);
        after.standard_cached(
            &image,
            transform,
            paint,
            &effects,
            None,
            &mut prepared.borrow_mut(),
        );
        let mut direct = Frame::black(4, 1);
        direct.standard_transformed(
            [image.width(), image.height()],
            image.rgba(),
            transform,
            paint,
            &effects,
            None,
        );
        assert_eq!(after.argb, direct.argb);
        assert_ne!(after.argb, [0xff000000u32 as i32; 4]);
        let failed =
            std::panic::catch_unwind(|| prepare_discarded_frame(&|| panic!("decode failed")));
        assert!(failed.is_err());
        assert!(!PREPARING_DISCARDED_FRAME.with(std::cell::Cell::get));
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
            LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: None,
            },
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

        let mut filtered = Frame::black(4, 1);
        filtered.standard_transformed(
            [5, 1],
            &[0, 255, 255, 255].repeat(5),
            LayerTransform {
                position: [-1.0, 0.0],
                scale: [1.0; 2],
                z_degrees: 0.0,
            },
            LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: None,
            },
            &[advhd_vm::LayerEffect::Inverse],
            Some((&mask, [0.0; 2])),
        );
        assert_eq!(filtered.argb, frame.argb);

        let image = std::rc::Rc::new(mask);
        let mut cache = LayerFilterCache::default();
        let mut transform = LayerTransform {
            position: [0.0; 2],
            scale: [1.0; 2],
            z_degrees: 0.0,
        };
        let paint = LayerPaint {
            linear_sampling: false,
            color: [1.0; 4],
            additive: false,
            source_rect: None,
        };
        let effects = [advhd_vm::LayerEffect::Inverse];
        let mut rendered = Vec::new();
        for (position, offset) in [(0.0, 0.0), (0.0, -2.0), (1.0, -2.0)] {
            transform.position[0] = position;
            let mask = Some((image.as_ref(), [offset, 0.0]));
            let mut cached = Frame::black(4, 1);
            cached.standard_cached(&image, transform, paint, &effects, mask, &mut cache);
            let mut expected = Frame::black(4, 1);
            expected.standard_transformed(
                [image.width(), image.height()],
                image.rgba(),
                transform,
                paint,
                &effects,
                mask,
            );
            assert_eq!(cached.argb, expected.argb);
            rendered.push(cached.argb);
        }
        assert_ne!(rendered[0], rendered[1]);
        assert_ne!(rendered[1], rendered[2]);
    }

    #[test]
    fn mosaic_midpoint_samples_the_blended_upper_left_pixel() {
        let mut previous = Frame::black(2, 2);
        previous.argb[0] = i32::from_be_bytes([255, 240, 20, 0]);
        let mut next = Frame::black(2, 2);
        next.argb[0] = i32::from_be_bytes([255, 0, 40, 200]);
        assert_eq!(
            previous.mosaic_transition(&next, 0.5).argb,
            [i32::from_be_bytes([255, 120, 30, 100]); 4]
        );
    }

    #[test]
    fn original_pass_six_adds_source_color_weighted_by_its_alpha() {
        let mut frame = Frame::black(1, 1);
        frame.argb[0] = i32::from_be_bytes([255, 50, 60, 70]);
        frame.standard_transformed(
            [1, 1],
            &[200, 100, 50, 128],
            LayerTransform {
                position: [0.0; 2],
                scale: [1.0; 2],
                z_degrees: 0.0,
            },
            LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: true,
                source_rect: None,
            },
            &[],
            None,
        );
        assert_eq!(frame.argb, [i32::from_be_bytes([255, 150, 110, 95])]);
    }

    #[test]
    fn diagonal_wipe_uses_native_half_progress_stripe_boundaries() {
        let mut old = Frame::black(16, 2);
        old.argb.fill(5);
        let mut next = Frame::black(16, 2);
        next.argb.fill(9);
        let effect = super::CapturedTransition::DiagonalStripeWipe;
        assert_eq!(old.compose_transition(&next, effect, 0.0).argb, old.argb);
        let frame = old.compose_transition(&next, effect, 0.5);
        assert_eq!(&frame.argb[..8], &[9; 8]);
        assert_eq!(&frame.argb[8..16], &[5; 8]);
        assert_eq!(&frame.argb[16..23], &[9; 7]);
        assert_eq!(&frame.argb[23..31], &[5; 8]);
        assert_eq!(frame.argb[31], 9);
        assert_eq!(old.compose_transition(&next, effect, 1.0).argb, next.argb);

        let mut old = Frame::black(16, 16);
        old.argb.fill(5);
        let mut next = Frame::black(16, 16);
        next.argb.fill(9);
        let reversed = old.compose_transition(
            &next,
            super::CapturedTransition::ReverseDiagonalStripeWipe,
            0.5,
        );
        assert_eq!(&reversed.argb[..8], &[9; 8]);
        assert_eq!(&reversed.argb[8..16], &[5; 8]);
        assert_eq!(reversed.argb[16], 5);
        assert_eq!(&reversed.argb[17..25], &[9; 8]);
        assert_eq!(&reversed.argb[25..32], &[5; 7]);
    }

    #[test]
    fn staggered_wipe_keeps_the_native_old_stripe_boundaries() {
        let mut old = Frame::black(1280, 1);
        old.argb.fill(5);
        let mut next = Frame::black(1280, 1);
        next.argb.fill(9);
        let frame =
            old.compose_transition(&next, super::CapturedTransition::StaggeredVerticalWipe, 0.5);
        assert_eq!(&frame.argb[526..529], &[9, 5, 9]);
        assert_eq!(&frame.argb[541..545], &[9, 5, 5, 9]);
        assert_eq!(&frame.argb[1264..], &[5; 16]);
        let reversed = old.compose_transition(
            &next,
            super::CapturedTransition::ReverseStaggeredVerticalWipe,
            0.5,
        );
        assert_eq!(&reversed.argb[..16], &[5; 16]);
        assert_eq!(&reversed.argb[735..738], &[9, 5, 5]);
        assert_eq!(&reversed.argb[751..754], &[9, 5, 9]);
        assert_eq!(&reversed.argb[768..], &[9; 512]);
    }

    #[test]
    fn reverse_horizontal_stagger_matches_original_effect8_rectangles() {
        let mut old = Frame::black(1280, 720);
        for (y, row) in old.argb.as_chunks_mut::<1280>().0.iter_mut().enumerate() {
            row.fill(0xff000000u32.cast_signed() + y as i32);
        }
        let mut next = Frame::black(1280, 720);
        next.argb.fill(0xffffffffu32.cast_signed());
        let evidence =
            include_str!("../../../tests/compatibility/ws2-transition-effect8-evidence.txt");
        for line in evidence.lines().filter(|line| !line.starts_with('#')) {
            let (elapsed, rectangles) = line.split_once(' ').unwrap();
            let elapsed: u32 = elapsed.parse().unwrap();
            let rectangles: Vec<(usize, usize)> = rectangles
                .split(',')
                .filter(|item| !item.is_empty() && *item != "-")
                .map(|item| {
                    let (y, height) = item.split_once(':').unwrap();
                    (y.parse().unwrap(), height.parse().unwrap())
                })
                .collect();
            let result = old.compose_transition(
                &next,
                super::CapturedTransition::ReverseStaggeredHorizontalWipe,
                elapsed as f32 / 1000.0,
            );
            for (y, row) in result.argb.as_chunks::<1280>().0.iter().enumerate() {
                let old_visible = rectangles
                    .iter()
                    .any(|&(top, height)| (top..top + height).contains(&y));
                let expected = if old_visible {
                    old.argb[y * 1280]
                } else {
                    next.argb[y * 1280]
                };
                assert!(
                    row.iter().all(|&pixel| pixel == expected),
                    "tick={elapsed}, y={y}"
                );
            }
        }
    }

    #[test]
    fn horizontal_stagger_reveals_each_row_strip_from_its_top() {
        let old = Frame::black(2, 64);
        let mut next = Frame::black(2, 64);
        next.argb.fill(0xffffffffu32.cast_signed());
        let result = old.compose_transition(
            &next,
            super::CapturedTransition::StaggeredHorizontalWipe,
            0.5,
        );
        for (row, revealed) in [
            (8, true),
            (9, false),
            (23, true),
            (24, false),
            (38, true),
            (39, false),
        ] {
            assert_eq!(
                result.argb[row * 2],
                if revealed { next.argb[0] } else { old.argb[0] }
            );
        }
    }

    #[test]
    fn reverse_crop_effects_use_the_other_axis_without_changing_the_uv_range() {
        let old = Frame::black(4, 4);
        let next = Frame::black(4, 4);
        for (progress, from_end, expected) in [
            (0.25, true, [std::f32::consts::FRAC_1_SQRT_2, 1.0]),
            (0.75, true, [0.0, 1.0 - std::f32::consts::FRAC_1_SQRT_2]),
            (0.25, false, [0.0, std::f32::consts::FRAC_1_SQRT_2]),
            (0.75, false, [1.0 - std::f32::consts::FRAC_1_SQRT_2, 1.0]),
        ] {
            let (_, interval) = old.crop_source(&next, progress, from_end);
            for (actual, expected) in interval.into_iter().zip(expected) {
                assert!((actual - expected).abs() < 0.000001);
            }
        }
    }

    #[test]
    fn position_map_samples_blue_from_the_previous_layer_pass() {
        use advhd_vm::LayerEffect;
        let mut frame = Frame::black(2, 1);
        frame.composite_effects(
            vec![20, 40, 10, 100, 0, 255, 255, 255],
            &[LayerEffect::Inverse, LayerEffect::PositionMap],
            None,
        );
        assert_eq!(
            frame.argb,
            [0xff0c0c0cu32.cast_signed(), 0xff000000u32.cast_signed()]
        );
    }

    #[test]
    fn additive_flash_switches_base_at_the_midpoint_and_clamps_rgb() {
        let mut old = Frame::black(1, 1);
        old.argb[0] = 0xffc82814u32.cast_signed();
        let mut next = Frame::black(1, 1);
        next.argb[0] = 0xff648c50u32.cast_signed();
        let effect = super::CapturedTransition::AdditiveFlash;
        for (progress, expected) in [
            (0.0, 0xffc82814u32),
            (0.25, 0xfffa6e3c),
            (0.5, 0xffffb464),
            (0.75, 0xffc8a05a),
            (1.0, 0xff648c50),
        ] {
            assert_eq!(
                old.compose_transition(&next, effect, progress).argb,
                [expected.cast_signed()]
            );
        }
    }

    #[test]
    fn reverse_slide_reveals_target_from_the_right() {
        let old = Frame::black(4, 1);
        let mut next = Frame::black(4, 1);
        next.argb.fill(0xffffffffu32.cast_signed());
        let effect = super::CapturedTransition::ReverseHorizontalSlide;
        assert_eq!(old.compose_transition(&next, effect, 0.0).argb, old.argb);
        let halfway = old.compose_transition(&next, effect, 0.5);
        assert_eq!(&halfway.argb[..2], &old.argb[..2]);
        assert_eq!(&halfway.argb[2..], &[0xff808080u32.cast_signed(); 2]);
        assert_eq!(old.compose_transition(&next, effect, 1.0).argb, next.argb);
    }

    #[test]
    fn shatter_motion_matches_native_at_half_progress() {
        let center = [640.0, 360.0];
        let grid = [16.0, 9.0];
        let ([x, y], q) = super::shatter_motion([40.0, 0.0], center, grid, 0.5);
        let (_, second_q) = super::shatter_motion([40.0, 40.0], center, grid, 0.5);
        assert!((x + 226.09634).abs() < 0.001);
        assert!((y + 76.30752).abs() < 0.001);
        assert!((1.0 - q - 0.9764483).abs() < 0.000001);
        assert!((360.0 * second_q - 13.311171).abs() < 0.001);

        let mut old = Frame::black(128, 128);
        old.argb.fill(0xffffffffu32.cast_signed());
        let next = Frame::black(128, 128);
        let effect = super::CapturedTransition::RadialShatter;
        assert_eq!(old.compose_transition(&next, effect, 0.0).argb, old.argb);
        assert_eq!(old.compose_transition(&next, effect, 1.0).argb, next.argb);
        let middle = old.compose_transition(&next, effect, 0.5);
        assert!(middle.argb.contains(&next.argb[0]));
        assert!(middle.argb.iter().any(|pixel| *pixel != next.argb[0]));
    }

    #[test]
    fn tiled_transitions_keep_the_native_1280_by_720_grid() {
        use super::CapturedTransition::{RadialShatter, TileReveal};

        let old = Frame::black(1280, 720);
        let mut next = Frame::black(1280, 720);
        let white = 0xffffffffu32.cast_signed();
        next.argb.fill(white);
        let frame = old.compose_transition(&next, TileReveal, 0.5);
        assert_eq!(frame.argb[39], 0xff808080u32.cast_signed());
        assert_eq!(frame.argb[40], old.argb[40]);
        assert_eq!(frame.argb[80], 0xff838383u32.cast_signed());
        assert_eq!(
            old.compose_transition(&next, TileReveal, 1.0).argb,
            next.argb
        );

        let shatter = next.compose_transition(&old, RadialShatter, 0.5);
        assert!(shatter.argb.contains(&old.argb[0]));
        assert!(shatter.argb.iter().any(|&pixel| pixel != old.argb[0]));
    }

    #[test]
    fn tiled_transitions_reject_empty_or_partial_grids() {
        use super::CapturedTransition::{RadialShatter, TileReveal};

        for effect in [TileReveal, RadialShatter] {
            for (width, height) in [(0, 0), (64, 48), (128, 96)] {
                let frame = Frame {
                    width,
                    height,
                    argb: vec![0; (width * height) as usize],
                };
                assert!(std::panic::catch_unwind(|| {
                    frame.compose_transition(&frame, effect, 0.5)
                })
                .is_err());
            }
        }
    }

    #[test]
    fn source_rectangle_keeps_original_pixel_coordinates() {
        let mut frame = Frame::black(4, 1);
        frame.standard_transformed(
            [4, 1],
            &[10, 0, 0, 255, 20, 0, 0, 255, 30, 0, 0, 255, 40, 0, 0, 255],
            LayerTransform {
                position: [0.0; 2],
                scale: [1.0; 2],
                z_degrees: 0.0,
            },
            LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: Some([1.0, 0.0, 2.0, 1.0]),
            },
            &[],
            None,
        );
        assert_eq!(
            frame.argb,
            [0xff000000, 0xff140000, 0xff1e0000, 0xff000000].map(u32::cast_signed),
        );
    }

    #[test]
    fn horizontal_crop_switches_from_old_right_to_new_left_after_midpoint() {
        let mut old = Frame::black(3, 1);
        let mut next = Frame::black(3, 1);
        old.argb = vec![
            0xff000010u32 as i32,
            0xff000020u32 as i32,
            0xff000030u32 as i32,
        ];
        next.argb = vec![
            0xff000040u32 as i32,
            0xff000050u32 as i32,
            0xff000060u32 as i32,
        ];
        let effect = super::CapturedTransition::HorizontalCrop;
        for (progress, expected) in [
            (0.0, old.argb.clone()),
            (0.5, vec![old.argb[2]; 3]),
            (0.501, vec![next.argb[0]; 3]),
            (1.0, next.argb.clone()),
        ] {
            assert_eq!(
                old.compose_transition(&next, effect, progress).argb,
                expected
            );
        }
    }

    #[test]
    fn vertical_crop_switches_from_old_top_to_new_bottom_after_midpoint() {
        let mut old = Frame::black(1, 3);
        old.argb = vec![
            0xff102030_u32 as i32,
            0xff203040_u32 as i32,
            0xff304050_u32 as i32,
        ];
        let mut next = Frame::black(1, 3);
        next.argb = vec![
            0xff405060_u32 as i32,
            0xff506070_u32 as i32,
            0xff607080_u32 as i32,
        ];
        let effect = super::CapturedTransition::VerticalCrop;
        assert_eq!(old.compose_transition(&next, effect, 0.0).argb, old.argb);
        assert_eq!(
            old.compose_transition(&next, effect, 0.5).argb,
            [old.argb[0]; 3]
        );
        assert_eq!(
            old.compose_transition(&next, effect, 0.51).argb,
            [next.argb[2]; 3]
        );
        assert_eq!(old.compose_transition(&next, effect, 1.0).argb, next.argb);
    }

    #[test]
    fn transition_zoom_scales_the_composited_canvas_about_its_center() {
        let mut source = Frame::black(4, 1);
        source.argb = vec![1, 2, 3, 4];
        assert_eq!(source.zoomed(1.0).argb, [1, 2, 3, 4]);
        assert_eq!(source.zoomed(2.0).argb, [2, 2, 3, 3]);
        assert_eq!(source.zoomed(10.0).argb, [2, 2, 3, 3]);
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
            LayerPaint {
                linear_sampling: false,
                color: [1.0; 4],
                additive: false,
                source_rect: None,
            },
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
                0xff00ff00u32 as i32,
                0xff00ff00u32 as i32,
                0xff00ff00u32 as i32
            ]
        );
    }
}

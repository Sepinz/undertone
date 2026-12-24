//! The moving pictures behind the words. Every motion completes a whole number
//! of turns per loop, so the last frame flows into the first.

use super::Shades;
use crate::dsp::Rng;
use std::f32::consts::TAU;

pub type Rgb = [f32; 3];

/// Where we are in the loop.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// 0..1
    pub turn: f32,
    pub loop_seconds: f32,
}

impl Moment {
    /// An angle that goes round about once every `seconds`, seam-free.
    fn angle(self, seconds: f32) -> f32 {
        let turns = (self.loop_seconds / seconds).round().max(1.0);
        (self.turn * turns).fract() * TAU
    }
}

pub struct Canvas<'p> {
    pub width: usize,
    pub height: usize,
    /// RGBA, 8 bit.
    pub pixels: &'p mut [u8],
    /// How bright red, green and blue are right now. 1 leaves them as they are.
    pub light: Rgb,
}

fn color(shades: &Shades, position: f32) -> Rgb {
    let x = position.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    let t = x - i as f32;
    std::array::from_fn(|c| {
        let (from, to) = (shades[i][c], shades[i + 1][c]);
        f32::from(from) + (f32::from(to) - f32::from(from)) * t
    })
}

fn lit(color: Rgb, light: Rgb) -> Rgb {
    std::array::from_fn(|c| color[c] * light[c])
}

/// Fixed pattern that hides the steps in slow gradients.
fn dither(x: usize, y: usize) -> f32 {
    const BAYER: [[f32; 4]; 4] = [
        [0.0, 8.0, 2.0, 10.0],
        [12.0, 4.0, 14.0, 6.0],
        [3.0, 11.0, 1.0, 9.0],
        [15.0, 7.0, 13.0, 5.0],
    ];
    BAYER[y % 4][x % 4] / 16.0
}

/// Smooth pictures are worked out on a coarse grid and filled in between.
/// `shade` gets coordinates where the picture is 1 high and centred on 0.
fn fill_smooth(canvas: &mut Canvas, cell: usize, shade: impl Fn(f32, f32) -> Rgb + Sync) {
    let (w, h) = (canvas.width, canvas.height);
    let (columns, rows) = (w / cell + 2, h / cell + 2);
    let scale = 1.0 / h as f32;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let grid: Vec<Rgb> = (0..columns * rows)
        .map(|i| {
            let x = (i % columns * cell) as f32;
            let y = (i / columns * cell) as f32;
            lit(shade((x - cx) * scale, (y - cy) * scale), canvas.light)
        })
        .collect();
    for_each_row(canvas, |y, row| {
        let (gy, ty) = (y / cell, (y % cell) as f32 / cell as f32);
        let top = &grid[gy * columns..(gy + 1) * columns];
        let bottom = &grid[(gy + 1) * columns..(gy + 2) * columns];
        let line: Vec<Rgb> = top
            .iter()
            .zip(bottom)
            .map(|(up, down)| std::array::from_fn(|c| up[c] + (down[c] - up[c]) * ty))
            .collect();
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (gx, tx) = (x / cell, (x % cell) as f32 / cell as f32);
            let (l, r) = (line[gx], line[gx + 1]);
            let grain = dither(x, y);
            for c in 0..3 {
                pixel[c] = (l[c] + (r[c] - l[c]) * tx + grain) as u8;
            }
            pixel[3] = 255;
        }
    });
}

/// Runs over all rows, sharing the work between processor cores.
pub fn for_each_row(canvas: &mut Canvas, work: impl Fn(usize, &mut [u8]) + Sync) {
    let stride = canvas.width * 4;
    // Small previews are quicker on one core than the cost of starting more.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = if canvas.width * canvas.height < 400_000 {
        1
    } else {
        cores.clamp(1, 8)
    };
    let band = canvas.height.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (i, rows) in canvas.pixels.chunks_mut(band * stride).enumerate() {
            let work = &work;
            let mut run = move || {
                for (j, row) in rows.chunks_exact_mut(stride).enumerate() {
                    work(i * band + j, row);
                }
            };
            if threads == 1 {
                run();
            } else {
                scope.spawn(run);
            }
        }
    });
}

pub fn plain(canvas: &mut Canvas, shades: &Shades) {
    fill_smooth(canvas, 16, |x, y| {
        let vignette = (x * x * 0.5 + y * y).sqrt();
        color(shades, 0.36 - vignette * 0.36)
    });
}

/// Slow light moving through deep water.
pub fn drift(canvas: &mut Canvas, shades: &Shades, now: Moment) {
    let aspect = canvas.width as f32 / canvas.height as f32;
    // (orbit seconds, start, orbit width, orbit height, glow, reach)
    const LIGHTS: [(f32, f32, f32, f32, f32, f32); 4] = [
        (24.0, 0.0, 0.40, 0.30, 0.62, 5.5),
        (31.0, 2.1, 0.34, 0.42, 0.40, 8.0),
        (19.0, 4.0, 0.48, 0.22, 0.30, 14.0),
        (40.0, 5.3, 0.20, 0.48, 0.36, 4.0),
    ];
    let lights = LIGHTS.map(|(seconds, start, ox, oy, glow, reach)| {
        let turn = now.angle(seconds) + start;
        (turn.cos() * ox * aspect, turn.sin() * oy, glow, reach)
    });
    let ripple = now.angle(12.0);
    fill_smooth(canvas, 8, |x, y| {
        let bend = (x * 3.1 + ripple).sin() * 0.05 + (y * 4.7 - ripple).cos() * 0.05;
        let (px, py) = (x + bend, y + bend * 0.7);
        let light: f32 = lights
            .iter()
            .map(|(lx, ly, glow, reach)| {
                let near = (px - lx).powi(2) + (py - ly).powi(2);
                glow / (1.0 + near * reach)
            })
            .sum();
        color(shades, (light - 0.24) * 0.78)
    });
}

/// Rings spreading from the middle, like a drop on a pond.
pub fn ripples(canvas: &mut Canvas, shades: &Shades, now: Moment) {
    let outward = now.angle(6.0);
    let breathe = now.angle(12.0).sin();
    fill_smooth(canvas, 6, |x, y| {
        let far = (x * x + y * y).sqrt();
        let ring = (far * 34.0 - outward).sin();
        let crest = ring.max(0.0).powi(3) / (1.0 + far * 3.2);
        let glow = (0.34 + 0.05 * breathe) / (1.0 + far * far * 5.0);
        color(shades, 0.06 + glow + crest * 0.42)
    });
}

/// Eight mirrored slices of a slowly folding pattern. Soft on purpose: sharp
/// stripes and flicker can be bad for people with epilepsy.
pub fn kaleidoscope(canvas: &mut Canvas, shades: &Shades, now: Moment) {
    const SLICE: f32 = TAU / 8.0;
    let (slow, slower) = (now.angle(24.0), now.angle(36.0));
    // Turning by one slice looks the same, so the loop has no seam.
    let spin = now.angle(30.0) / 8.0;
    fill_smooth(canvas, 4, |x, y| {
        let far = (x * x + y * y).sqrt();
        let around = (y.atan2(x) + spin).rem_euclid(SLICE);
        let (sin, cos) = around.min(SLICE - around).sin_cos();
        let (px, py) = (far * cos, far * sin);
        let bent_x = px * 8.0 + (py * 13.0 + slow).sin() * 0.8;
        let bent_y = py * 11.0 + (px * 7.0 - slower).cos() * 0.8;
        let petals = (bent_x + slow.sin() * 1.3).sin() * (bent_y + slower.cos()).cos();
        let rings = (far * 13.0 - slow + petals * 1.6).sin();
        let light = 0.44 + 0.27 * petals + 0.13 * rings;
        color(shades, light / (1.0 + far * far * 1.2))
    });
}

/// Lights pictures and videos that were not drawn here.
pub fn relight(canvas: &mut Canvas) {
    let light = canvas.light;
    for_each_row(canvas, |y, row| {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let grain = dither(x, y);
            for (value, light) in pixel[..3].iter_mut().zip(light) {
                *value = (f32::from(*value) * light + grain) as u8;
            }
        }
    });
}

/// Carries a frequency in the color: blue swells while green gives way a little,
/// so the brightness stays almost the same. The brightness of a pixel can never
/// change by more than half of what counts as a flash (10%, WCAG 2.3.1), and red
/// stays out of it because that is the riskiest color for photosensitive people.
pub fn color_pulse(now: Moment, hz: f32) -> Rgb {
    const BLUE: f32 = 0.14;
    const GREEN: f32 = 0.014;
    let swell = now.angle(1.0 / hz).sin();
    [1.0, 1.0 - GREEN * swell, 1.0 + BLUE * swell]
}

/// How bright a breathing picture is: from dim to full and back about 6 times a
/// minute, starting dim.
pub fn breath(now: Moment) -> f32 {
    const DIMMEST: f32 = 0.6;
    let full = 0.5 - 0.5 * now.angle(10.0).cos();
    DIMMEST + (1.0 - DIMMEST) * full
}

/// A quiet night sky.
pub fn stars(canvas: &mut Canvas, shades: &Shades, now: Moment) {
    fill_smooth(canvas, 16, |x, y| {
        color(shades, 0.10 + (y + 0.5) * 0.24 + x * 0.03)
    });
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let light = lit(color(shades, 1.0), canvas.light);
    let sway = now.angle(60.0);
    let mut rng = Rng::new(11);
    let count = (150.0 * (w / h).max(0.6)) as usize;
    for _ in 0..count {
        let (x, y) = (rng.unit(), rng.unit());
        let depth = rng.unit().powi(3);
        let twinkle = now.angle(rng.between(3.0, 9.0)) + rng.unit() * TAU;
        let bright = (0.25 + 0.75 * depth) * (0.65 + 0.35 * twinkle.sin());
        let radius = h * (0.0009 + 0.0032 * depth);
        let shift = h * 0.012 * (0.3 + depth);
        let centre = (x * w + sway.cos() * shift, y * h + sway.sin() * shift);
        dot(canvas, centre, radius, light, bright);
    }
}

fn dot(canvas: &mut Canvas, (cx, cy): (f32, f32), radius: f32, light: Rgb, bright: f32) {
    let reach = (radius * 4.0).max(1.5);
    let clip = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
    let (x0, x1) = (
        clip(cx - reach, canvas.width),
        clip(cx + reach + 1.0, canvas.width),
    );
    let (y0, y1) = (
        clip(cy - reach, canvas.height),
        clip(cy + reach + 1.0, canvas.height),
    );
    for y in y0..y1 {
        for x in x0..x1 {
            let far = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let core = (1.0 - (far - radius).max(0.0)).clamp(0.0, 1.0);
            let halo = (1.0 - far / reach).max(0.0).powi(2) * 0.35;
            let cover = (core + halo).min(1.0) * bright;
            let i = (y * canvas.width + x) * 4;
            for (value, target) in canvas.pixels[i..i + 3].iter_mut().zip(light) {
                *value = (f32::from(*value) + (target - f32::from(*value)) * cover) as u8;
            }
        }
    }
}

/// The user's own picture, breathing very slowly in and out. `source` is the
/// same shape as the canvas and slightly larger.
pub fn still(canvas: &mut Canvas, source: &image::RgbaImage, now: Moment) {
    zoomed(canvas, source, 0.04 * (0.5 - 0.5 * now.angle(30.0).cos()));
}

/// The picture with `closer`, a small part of its size, left out around the edge.
pub fn zoomed(canvas: &mut Canvas, source: &image::RgbaImage, closer: f32) {
    let zoom = 1.0 - closer;
    let (sw, sh) = (source.width() as f32, source.height() as f32);
    let (step_x, step_y) = (
        (sw - 1.0) * zoom / canvas.width as f32,
        (sh - 1.0) * zoom / canvas.height as f32,
    );
    let (left, top) = (
        (sw - 1.0) * (1.0 - zoom) / 2.0,
        (sh - 1.0) * (1.0 - zoom) / 2.0,
    );
    let raw = source.as_raw();
    let stride = source.width() as usize * 4;
    let (last_x, last_y) = (source.width() as usize - 1, source.height() as usize - 1);
    for_each_row(canvas, |y, row| {
        let fy = top + y as f32 * step_y;
        let (y0, ty) = (fy as usize, fy.fract());
        let (r0, r1) = (y0.min(last_y) * stride, (y0 + 1).min(last_y) * stride);
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let fx = left + x as f32 * step_x;
            let (x0, tx) = (fx as usize, fx.fract());
            let (c0, c1) = (x0.min(last_x) * 4, (x0 + 1).min(last_x) * 4);
            for c in 0..3 {
                let read = |i: usize| f32::from(raw[i + c]);
                let upper = read(r0 + c0) + (read(r0 + c1) - read(r0 + c0)) * tx;
                let lower = read(r1 + c0) + (read(r1 + c1) - read(r1 + c0)) * tx;
                pixel[c] = (upper + (lower - upper) * ty + 0.5) as u8;
            }
            pixel[3] = 255;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relative luminance as WCAG defines it.
    fn luminance(color: Rgb) -> f32 {
        let linear = color.map(|v| {
            let v = (v / 255.0).clamp(0.0, 1.0);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
    }

    #[test]
    fn a_color_pulse_stays_far_below_a_flash() {
        let loop_seconds = 30.0;
        let lights: Vec<Rgb> = (0..900)
            .map(|frame| {
                let turn = frame as f32 / 900.0;
                color_pulse(Moment { turn, loop_seconds }, 10.0)
            })
            .collect();
        assert!(
            lights.iter().all(|light| light[0] == 1.0),
            "red never moves"
        );
        for i in 0..6 * 6 * 6 {
            let pixel = [i / 36, i / 6 % 6, i % 6].map(|step| step as f32 * 51.0);
            let seen = lights.iter().map(|light| luminance(lit(pixel, *light)));
            let (low, high) = seen.fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(v), h.max(v)));
            assert!(high - low < 0.05, "{pixel:?} {}", high - low);
        }
    }
}

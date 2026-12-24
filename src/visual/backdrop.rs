//! The moving pictures behind the words. Every motion completes a whole number
//! of turns per loop, so the last frame flows into the first.

use super::Palette;
use crate::dsp::Rng;
use std::f32::consts::TAU;

type Rgb = [f32; 3];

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
}

fn color(palette: &Palette, position: f32) -> Rgb {
    let x = position.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    let t = x - i as f32;
    std::array::from_fn(|c| {
        let (from, to) = (palette.colors[i][c], palette.colors[i + 1][c]);
        f32::from(from) + (f32::from(to) - f32::from(from)) * t
    })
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
            shade((x - cx) * scale, (y - cy) * scale)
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

pub fn plain(canvas: &mut Canvas, palette: &Palette) {
    fill_smooth(canvas, 16, |x, y| {
        let vignette = (x * x * 0.5 + y * y).sqrt();
        color(palette, 0.36 - vignette * 0.36)
    });
}

/// Slow light moving through deep water.
pub fn drift(canvas: &mut Canvas, palette: &Palette, now: Moment) {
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
        color(palette, (light - 0.24) * 0.78)
    });
}

/// Rings spreading from the middle, like a drop on a pond.
pub fn ripples(canvas: &mut Canvas, palette: &Palette, now: Moment) {
    let outward = now.angle(6.0);
    let breathe = now.angle(12.0).sin();
    fill_smooth(canvas, 6, |x, y| {
        let far = (x * x + y * y).sqrt();
        let ring = (far * 34.0 - outward).sin();
        let crest = ring.max(0.0).powi(3) / (1.0 + far * 3.2);
        let glow = (0.34 + 0.05 * breathe) / (1.0 + far * far * 5.0);
        color(palette, 0.06 + glow + crest * 0.42)
    });
}

/// A quiet night sky.
pub fn stars(canvas: &mut Canvas, palette: &Palette, now: Moment) {
    fill_smooth(canvas, 16, |x, y| {
        color(palette, 0.10 + (y + 0.5) * 0.24 + x * 0.03)
    });
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let light = color(palette, 1.0);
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
    let zoom = 1.0 - 0.04 * (0.5 - 0.5 * now.angle(30.0).cos());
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

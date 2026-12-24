//! Draws one finished frame: backdrop, then words.

use super::backdrop::{self, Canvas, Moment, for_each_row};
use super::schedule::{FPS, Schedule, Shown};
use super::text::{Fonts, TextMask, draw_text};
use super::{PALETTES, Palette};
use crate::dsp::Rng;
use crate::model::{Backdrop, Picture};
use anyhow::{Context, Result};
use std::path::Path;

pub struct Renderer {
    width: usize,
    height: usize,
    picture: Picture,
    lines: Vec<String>,
    schedule: Schedule,
    still: Option<image::RgbaImage>,
    fonts: Option<Fonts>,
    /// Only the line on screen is kept, not all of them.
    drawn: Option<(usize, TextMask)>,
}

impl Renderer {
    pub fn new(picture: &Picture, lines: &[&str], width: u32, height: u32) -> Result<Self> {
        let still = match &picture.backdrop {
            Backdrop::Image(path) => Some(load_cover(path, width, height)?),
            _ => None,
        };
        Ok(Self {
            width: width as usize,
            height: height as usize,
            schedule: Schedule::new(picture, lines.len()),
            lines: lines.iter().map(|l| (*l).to_owned()).collect(),
            picture: picture.clone(),
            still,
            fonts: Fonts::load(),
            drawn: None,
        })
    }

    pub fn loop_frames(&self) -> u32 {
        self.schedule.loop_frames
    }

    /// Make the loop follow the length of the user's own video.
    pub fn fit_film(&mut self, film_frames: u32) {
        self.schedule.fit_film(film_frames);
    }

    /// `film` is the matching frame of the user's own video, if that is the backdrop.
    pub fn render(&mut self, frame: u32, film: Option<&[u8]>, pixels: &mut [u8]) {
        debug_assert_eq!(pixels.len(), self.width * self.height * 4);
        let frame = frame % self.schedule.loop_frames;
        let now = Moment {
            turn: frame as f32 / self.schedule.loop_frames as f32,
            loop_seconds: self.schedule.loop_frames as f32 / FPS as f32,
        };
        let palette: &Palette = &PALETTES[self.picture.palette % PALETTES.len()];
        let mut canvas = Canvas {
            width: self.width,
            height: self.height,
            pixels,
        };
        match (&self.picture.backdrop, &self.still, film) {
            (Backdrop::Drift, ..) => backdrop::drift(&mut canvas, palette, now),
            (Backdrop::Ripples, ..) => backdrop::ripples(&mut canvas, palette, now),
            (Backdrop::Stars, ..) => backdrop::stars(&mut canvas, palette, now),
            (Backdrop::Image(_), Some(still), _) => backdrop::still(&mut canvas, still, now),
            (Backdrop::Video(_), _, Some(film)) if film.len() == canvas.pixels.len() => {
                canvas.pixels.copy_from_slice(film);
            }
            _ => backdrop::plain(&mut canvas, palette),
        }
        if let Some(shown) = self.schedule.at(frame) {
            self.write_line(&mut canvas, shown);
        }
    }

    fn write_line(&mut self, canvas: &mut Canvas, shown: Shown) {
        let ready = matches!(&self.drawn, Some((line, _)) if *line == shown.line);
        if !ready {
            let Some(fonts) = &mut self.fonts else { return };
            // Tall pictures are narrow, so size by the shorter side.
            let size = self.width.min(self.height) as f32 * self.picture.text_size;
            let room = self.width as f32 * 0.84;
            let mask = draw_text(fonts, &self.lines[shown.line], size, room);
            self.drawn = Some((shown.line, mask));
        }
        let Some((_, mask)) = &self.drawn else { return };
        let (left, top) = self.position(mask, shown.slot);
        let opacity = self.picture.text_opacity * shown.strength;
        for_each_row(canvas, |y, row| {
            let Some(my) = y.checked_sub(top).filter(|my| *my < mask.height) else {
                return;
            };
            let ink = &mask.ink[my * mask.width..][..mask.width];
            let shadow = &mask.shadow[my * mask.width..][..mask.width];
            let pixels = row.as_chunks_mut::<4>().0.iter_mut().skip(left);
            for ((pixel, ink), shadow) in pixels.zip(ink).zip(shadow) {
                let ink = f32::from(*ink) / 255.0 * opacity;
                let shade = 1.0 - f32::from(*shadow) / 255.0 * opacity * 0.5;
                for value in &mut pixel[..3] {
                    let under = f32::from(*value) * shade;
                    *value = (under + (255.0 - under) * ink) as u8;
                }
            }
        });
    }

    fn position(&self, mask: &TextMask, slot: u32) -> (usize, usize) {
        let room_x = self.width.saturating_sub(mask.width);
        let room_y = self.height.saturating_sub(mask.height);
        if !self.picture.scatter {
            return (room_x / 2, room_y / 2);
        }
        let mut rng = Rng::new(slot + 1);
        // The first few draws of nearby seeds look alike, so skip them.
        for _ in 0..4 {
            rng.next_u32();
        }
        let pick = |room: usize, at: f32| (room as f32 * (0.06 + 0.88 * at)) as usize;
        (pick(room_x, rng.unit()), pick(room_y, rng.unit()))
    }
}

/// Opens a picture and crops it to fill the frame.
fn load_cover(path: &Path, width: u32, height: u32) -> Result<image::RgbaImage> {
    let mut reader = image::ImageReader::open(path)
        .with_context(|| format!("Could not open {}", path.display()))?
        .with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(1 << 30);
    reader.limits(limits);
    let picture = reader
        .decode()
        .with_context(|| format!("{} is not a picture this app can read", path.display()))?;
    let (w, h) = (width + width / 24, height + height / 24);
    // Crop before scaling: a long thin picture would be enormous at full scale.
    let (from_w, from_h) = (picture.width(), picture.height());
    let scale = (f64::from(from_w) / f64::from(w)).min(f64::from(from_h) / f64::from(h));
    let cut = |side: u32, from: u32| ((f64::from(side) * scale) as u32).clamp(1, from);
    let (cut_w, cut_h) = (cut(w, from_w), cut(h, from_h));
    Ok(picture
        .crop_imm((from_w - cut_w) / 2, (from_h - cut_h) / 2, cut_w, cut_h)
        .resize_exact(w, h, image::imageops::FilterType::Triangle)
        .into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TextMode;

    const W: u32 = 160;
    const H: u32 = 90;

    fn renderer(backdrop: Backdrop, text_mode: TextMode) -> Renderer {
        let picture = Picture {
            backdrop,
            text_mode,
            text_opacity: 1.0,
            text_size: 0.15,
            ..Default::default()
        };
        Renderer::new(&picture, &["I am calm", "I am here"], W, H).unwrap()
    }

    fn frame(r: &mut Renderer, n: u32) -> Vec<u8> {
        let mut pixels = vec![0; (W * H * 4) as usize];
        r.render(n, None, &mut pixels);
        pixels
    }

    fn difference(one: &[u8], two: &[u8]) -> f32 {
        let sum: u32 = one
            .iter()
            .zip(two)
            .map(|(p, q)| u32::from(p.abs_diff(*q)))
            .sum();
        sum as f32 / one.len() as f32
    }

    #[test]
    fn a_very_thin_picture_does_not_eat_the_memory() {
        let name = format!("undertone-test-{}-thin.png", std::process::id());
        let path = std::env::temp_dir().join(name);
        image::RgbaImage::new(1, 30_000).save(&path).unwrap();
        let cover = load_cover(&path, W, H).unwrap();
        assert_eq!(cover.dimensions(), (W + W / 24, H + H / 24));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_seam_is_as_smooth_as_any_other_step() {
        for backdrop in [Backdrop::Drift, Backdrop::Ripples, Backdrop::Stars] {
            let mut r = renderer(backdrop.clone(), TextMode::Off);
            let n = r.loop_frames();
            let usual = difference(&frame(&mut r, 100), &frame(&mut r, 101));
            let seam = difference(&frame(&mut r, n - 1), &frame(&mut r, 0));
            assert!(seam <= usual * 2.0 + 0.1, "{backdrop:?} {seam} {usual}");
            let later = difference(&frame(&mut r, 0), &frame(&mut r, n / 3));
            assert!(later > seam, "{backdrop:?} does not move");
        }
    }

    #[test]
    fn words_appear_and_go_away() {
        let mut with = renderer(Backdrop::Plain, TextMode::Faint);
        let mut without = renderer(Backdrop::Plain, TextMode::Off);
        let middle = with.schedule.loop_frames / 12;
        assert!(difference(&frame(&mut with, middle), &frame(&mut without, middle)) > 0.4);
        assert!(difference(&frame(&mut with, 0), &frame(&mut without, 0)) < 0.2);
    }

    #[test]
    fn odd_pictures_fill_the_frame_and_bad_ones_say_so() {
        let folder = std::env::temp_dir();
        let path = folder.join(format!("undertone-test-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(7, 301, image::Rgba([200, 30, 30, 255]))
            .save(&path)
            .unwrap();
        let mut r = renderer(Backdrop::Image(path.clone()), TextMode::Off);
        let pixels = frame(&mut r, 40);
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0].abs_diff(200) < 3 && p[3] == 255)
        );
        std::fs::write(&path, "not a picture").unwrap();
        let picture = Picture {
            backdrop: Backdrop::Image(path.clone()),
            ..Default::default()
        };
        assert!(Renderer::new(&picture, &[], W, H).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn scattered_words_stay_inside_the_picture() {
        let mut r = renderer(Backdrop::Plain, TextMode::Faint);
        r.picture.scatter = true;
        for slot in 0..200 {
            let mask = TextMask {
                width: 60,
                height: 20,
                ink: vec![],
                shadow: vec![],
            };
            let (x, y) = r.position(&mask, slot);
            assert!(x + 60 <= W as usize && y + 20 <= H as usize);
        }
    }
}

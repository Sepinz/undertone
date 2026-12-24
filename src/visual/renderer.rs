//! Draws one finished frame: backdrop, then words.

use super::Shades;
use super::backdrop::{self, Canvas, Moment, for_each_row};
use super::photos::{Album, load_cover};
use super::schedule::{FPS, Schedule, Shown};
use super::text::{Fonts, TextMask, draw_text};
use crate::dsp::Rng;
use crate::model::{Backdrop, MAX_TEXT_SIZE, MIN_TEXT_SIZE, Picture, TextMode};
use anyhow::Result;

/// Keeps the size of a line apart from where it is.
const SIZE_DICE: u32 = 1_000_003;

/// Chance that comes out the same every time a loop gets to this slot.
fn dice(slot: u32, kind: u32) -> Rng {
    let mut rng = Rng::new(slot.wrapping_add(kind));
    // The first few draws of nearby seeds look alike, so skip them.
    for _ in 0..4 {
        rng.next_u32();
    }
    rng
}

pub struct Renderer {
    width: usize,
    height: usize,
    picture: Picture,
    shades: Shades,
    lines: Vec<String>,
    schedule: Schedule,
    still: Option<image::RgbaImage>,
    album: Option<Album>,
    fonts: Option<Fonts>,
    /// Only the line on screen is kept, not all of them, and the size it has.
    drawn: Option<(usize, f32, TextMask)>,
}

impl Renderer {
    pub fn new(
        picture: &Picture,
        shades: Shades,
        lines: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let still = match &picture.backdrop {
            Backdrop::Image(path) => Some(load_cover(path, width, height)?),
            _ => None,
        };
        let album = match &picture.backdrop {
            Backdrop::Photos => Some(Album::new(&picture.photos, width, height)?),
            _ => None,
        };
        Ok(Self {
            width: width as usize,
            height: height as usize,
            schedule: Schedule::new(picture, lines.len()),
            lines: lines.iter().map(|l| (*l).to_owned()).collect(),
            picture: picture.clone(),
            shades,
            still,
            album,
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

    /// Repeat after this many frames instead. Only for a picture without words.
    pub fn set_loop(&mut self, frames: u32) {
        self.schedule.loop_frames = frames.max(1);
    }

    /// Takes over photos that `old` has already opened, if they are the same.
    pub fn reuse(&mut self, old: Self) {
        if let (Some(new), Some(old)) = (&mut self.album, old.album)
            && new.is_like(&old)
        {
            *new = old;
        }
    }

    /// While stopped, show a moment where a line is on screen.
    pub fn resting_frame(&self) -> u32 {
        match self.picture.text_mode {
            TextMode::Faint => self.schedule.slot_frames() / 2,
            TextMode::Off | TextMode::Flash => 0,
        }
    }

    /// `film` is the matching frame of the user's own video, if that is the backdrop.
    pub fn render(&mut self, frame: u32, film: Option<&[u8]>, pixels: &mut [u8]) -> Result<()> {
        debug_assert_eq!(pixels.len(), self.width * self.height * 4);
        let frame = frame % self.schedule.loop_frames;
        let now = Moment {
            turn: frame as f32 / self.schedule.loop_frames as f32,
            loop_seconds: self.schedule.loop_frames as f32 / FPS as f32,
        };
        let light = if self.picture.breathe {
            backdrop::breath(now)
        } else {
            1.0
        };
        let light = match self.picture.color_hz {
            Some(hz) => backdrop::color_pulse(now, hz).map(|c| c * light),
            None => [light; 3],
        };
        let shades = &self.shades;
        let mut canvas = Canvas {
            width: self.width,
            height: self.height,
            pixels,
            light,
        };
        match (&self.picture.backdrop, &self.still, film) {
            (Backdrop::Drift, ..) => backdrop::drift(&mut canvas, shades, now),
            (Backdrop::Ripples, ..) => backdrop::ripples(&mut canvas, shades, now),
            (Backdrop::Stars, ..) => backdrop::stars(&mut canvas, shades, now),
            (Backdrop::Kaleidoscope, ..) => backdrop::kaleidoscope(&mut canvas, shades, now),
            (Backdrop::Image(_), Some(still), _) => {
                backdrop::still(&mut canvas, still, now);
                backdrop::relight(&mut canvas);
            }
            (Backdrop::Video(_), _, Some(film)) if film.len() == canvas.pixels.len() => {
                canvas.pixels.copy_from_slice(film);
                backdrop::relight(&mut canvas);
            }
            (Backdrop::Photos, ..) => {
                if let (Some(album), Some(slide)) = (&mut self.album, self.schedule.slide(frame)) {
                    album.draw(&mut canvas, slide)?;
                    backdrop::relight(&mut canvas);
                }
            }
            _ => backdrop::plain(&mut canvas, shades),
        }
        if let Some(shown) = self.schedule.at(frame) {
            self.write_line(&mut canvas, shown);
        }
        Ok(())
    }

    fn write_line(&mut self, canvas: &mut Canvas, shown: Shown) {
        let size = self.text_size(shown.slot);
        let ready = matches!(&self.drawn, Some((line, s, _)) if (*line, *s) == (shown.line, size));
        if !ready {
            let Some(mask) = self.draw_line(shown.line, size) else {
                return;
            };
            self.drawn = Some((shown.line, size, mask));
        }
        let Some((.., mask)) = &self.drawn else {
            return;
        };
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

    fn draw_line(&mut self, line: usize, size: f32) -> Option<TextMask> {
        let fonts = self.fonts.as_mut()?;
        // Tall pictures are narrow, so size by the shorter side.
        let side = self.width.min(self.height) as f32;
        let room = self.width as f32 * 0.84;
        let text = &self.lines[line];
        let mask = draw_text(fonts, text, size * side, room);
        // Chance may not make a long line too tall for the picture.
        let chosen = self.picture.text_size;
        if mask.height > self.height && size > chosen {
            return Some(draw_text(fonts, text, chosen * side, room));
        }
        Some(mask)
    }

    /// How large a line is the time it shows in `slot`.
    fn text_size(&self, slot: u32) -> f32 {
        let chosen = self.picture.text_size;
        if !self.picture.mix_sizes {
            return chosen;
        }
        let low = (chosen / 2.0).max(MIN_TEXT_SIZE);
        let high = (chosen * 2.0).min(MAX_TEXT_SIZE);
        // By ratio, so that half and double the size are equally likely.
        let size = low * (high / low).powf(dice(slot, SIZE_DICE).unit());
        size.clamp(low, high)
    }

    fn position(&self, mask: &TextMask, slot: u32) -> (usize, usize) {
        let room_x = self.width.saturating_sub(mask.width);
        let room_y = self.height.saturating_sub(mask.height);
        if !self.picture.scatter {
            return (room_x / 2, room_y / 2);
        }
        let mut rng = dice(slot, 1);
        let pick = |room: usize, at: f32| (room as f32 * (0.06 + 0.88 * at)) as usize;
        (pick(room_x, rng.unit()), pick(room_y, rng.unit()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 160;
    const H: u32 = 90;
    const SHADES: Shades = crate::visual::PALETTES[0].colors;

    fn renderer(backdrop: Backdrop, text_mode: TextMode) -> Renderer {
        let picture = Picture {
            backdrop,
            text_mode,
            text_opacity: 1.0,
            text_size: 0.15,
            ..Default::default()
        };
        Renderer::new(&picture, SHADES, &["I am calm", "I am here"], W, H).unwrap()
    }

    fn frame(r: &mut Renderer, n: u32) -> Vec<u8> {
        let mut pixels = vec![0; (W * H * 4) as usize];
        r.render(n, None, &mut pixels).unwrap();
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
    fn the_seam_is_as_smooth_as_any_other_step() {
        for backdrop in [
            Backdrop::Drift,
            Backdrop::Ripples,
            Backdrop::Stars,
            Backdrop::Kaleidoscope,
        ] {
            let mut r = renderer(backdrop.clone(), TextMode::Off);
            let n = r.loop_frames();
            let usual = difference(&frame(&mut r, 100), &frame(&mut r, 101));
            let seam = difference(&frame(&mut r, n - 1), &frame(&mut r, 0));
            assert!(seam <= usual * 2.0 + 0.1, "{backdrop:?} {seam} {usual}");
            let later = difference(&frame(&mut r, 0), &frame(&mut r, n / 3));
            assert!(later > seam, "{backdrop:?} does not move");
        }
    }

    fn brightness(pixels: &[u8]) -> f32 {
        let sum: u32 = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[..3].iter().map(|v| u32::from(*v)).sum::<u32>())
            .sum();
        sum as f32 / (pixels.len() * 3 / 4) as f32
    }

    #[test]
    fn a_breathing_picture_swells_slowly_and_never_flashes() {
        for backdrop in [Backdrop::Plain, Backdrop::Kaleidoscope, Backdrop::Drift] {
            let mut r = renderer(backdrop.clone(), TextMode::Off);
            r.picture.breathe = true;
            r.schedule.fit_film(24 * FPS);
            let n = r.loop_frames();
            let all: Vec<f32> = (0..n)
                .step_by(6)
                .map(|i| brightness(&frame(&mut r, i)))
                .collect();
            let (low, high) = all
                .iter()
                .fold((f32::MAX, 0.0f32), |(l, h), b| (l.min(*b), h.max(*b)));
            assert!(high > low * 1.3, "{backdrop:?} {low} {high}");
            // Five steps make a second. No second changes much.
            for pair in all.windows(6) {
                assert!((pair[5] - pair[0]).abs() < high * 0.2, "{backdrop:?}");
            }
        }
    }

    #[test]
    fn the_light_breathes_in_step_with_ten_seconds() {
        for backdrop in [
            Backdrop::Drift,
            Backdrop::Ripples,
            Backdrop::Stars,
            Backdrop::Kaleidoscope,
        ] {
            let mut r = renderer(backdrop.clone(), TextMode::Off);
            r.picture.breathe = true;
            r.schedule = Schedule::new(&r.picture, 0);
            let seconds = r.loop_frames() / FPS;
            assert_eq!(seconds % 10, 0);
            let light: Vec<f32> = (0..seconds)
                .map(|second| brightness(&frame(&mut r, second * FPS)))
                .collect();
            for (breath, light) in light.chunks(10).enumerate() {
                // Breathing in for five seconds, then out for five.
                let brightest = (0..10).max_by(|a, b| light[*a].total_cmp(&light[*b]));
                assert!(
                    brightest.is_some_and(|second| (4..=6).contains(&second)),
                    "{backdrop:?} {breath} {light:.0?}"
                );
            }
        }
    }

    #[test]
    fn the_color_pulses_exactly_as_often_as_asked() {
        for backdrop in [
            Backdrop::Plain,
            Backdrop::Drift,
            Backdrop::Stars,
            Backdrop::Kaleidoscope,
        ] {
            for hz in [0.5, 6.0, 7.83, 10.0, 12.0] {
                let mut r = renderer(backdrop.clone(), TextMode::Off);
                r.picture.color_hz = Some(hz);
                let frames = r.loop_frames();
                // Blue compared with red, so the moving picture itself drops out.
                let blue: Vec<f32> = (0..frames)
                    .map(|i| {
                        let pixels = frame(&mut r, i);
                        let sum = |c: usize| -> f32 {
                            pixels[c..].iter().step_by(4).map(|v| f32::from(*v)).sum()
                        };
                        sum(2) / sum(1)
                    })
                    .collect();
                let mean = blue.iter().sum::<f32>() / frames as f32;
                let strength = |turns: u32| {
                    let (mut x, mut y) = (0.0, 0.0);
                    for (i, value) in blue.iter().enumerate() {
                        let angle = i as f32 * turns as f32 / frames as f32 * std::f32::consts::TAU;
                        x += (value - mean) * angle.cos();
                        y += (value - mean) * angle.sin();
                    }
                    x.hypot(y)
                };
                let seconds = frames as f32 / FPS as f32;
                let strongest =
                    (4..frames / 2).max_by(|a, b| strength(*a).total_cmp(&strength(*b)));
                let found = strongest.unwrap() as f32 / seconds;
                assert!((found - hz).abs() < 0.03, "{backdrop:?} {hz} {found}");
            }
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
        assert!(Renderer::new(&picture, SHADES, &[], W, H).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mixed_sizes_differ_but_stay_around_the_chosen_one() {
        let mut r = renderer(Backdrop::Plain, TextMode::Faint);
        for chosen in [MIN_TEXT_SIZE, 0.07, MAX_TEXT_SIZE] {
            r.picture.text_size = chosen;
            r.picture.mix_sizes = false;
            assert!((0..200).all(|slot| r.text_size(slot) == chosen));
            r.picture.mix_sizes = true;
            let sizes: Vec<f32> = (0..200).map(|slot| r.text_size(slot)).collect();
            let (low, high) = (
                (chosen / 2.0).max(MIN_TEXT_SIZE),
                (chosen * 2.0).min(MAX_TEXT_SIZE),
            );
            assert!(sizes.iter().all(|s| (low..=high).contains(s)), "{chosen}");
            let part = |s: &f32| (s / low).ln() / (high / low).ln();
            let share = |from: f32, to: f32| {
                let inside = sizes.iter().filter(|s| (from..to).contains(&part(s)));
                inside.count() as f32 / sizes.len() as f32
            };
            for third in 0..3 {
                let from = third as f32 / 3.0;
                assert!(share(from, from + 1.0 / 3.0) > 0.2, "{chosen} {third}");
            }
            let same: Vec<f32> = (0..200).map(|slot| r.text_size(slot)).collect();
            assert_eq!(sizes, same, "a loop repeats exactly");
        }
    }

    #[test]
    fn one_line_changes_size_from_one_time_to_the_next() {
        let picture = Picture {
            backdrop: Backdrop::Plain,
            text_opacity: 1.0,
            mix_sizes: true,
            ..Default::default()
        };
        let mut r = Renderer::new(&picture, SHADES, &["I am calm"], W, H).unwrap();
        let slot = r.schedule.slot_frames();
        let heights: std::collections::HashSet<usize> = (0..4)
            .map(|n| {
                frame(&mut r, slot * n + slot / 2);
                r.drawn.as_ref().unwrap().2.height
            })
            .collect();
        assert!(heights.len() > 2, "{heights:?}");
    }

    #[test]
    fn a_long_line_is_not_made_larger_than_the_picture() {
        let text = "I am calm and steady today ".repeat(5);
        let mut r = renderer(Backdrop::Plain, TextMode::Faint);
        r.lines = vec![text];
        r.picture.text_size = 0.09;
        r.picture.mix_sizes = true;
        for slot in 0..50 {
            let size = r.text_size(slot);
            let mask = r.draw_line(0, size).unwrap();
            assert!(mask.height <= H as usize, "{slot} {}", mask.height);
        }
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

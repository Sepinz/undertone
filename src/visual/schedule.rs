//! When each line shows, and how long the picture runs before it repeats.

use crate::model::{Backdrop, Picture, TextMode};

pub const FPS: u32 = 30;
/// A loop is at least this long, so the backdrop has time to move.
const MIN_LOOP_FRAMES: u32 = 24 * FPS;
/// Room for three breaths of ten seconds. A loop holds whole breaths, so in a
/// short one they would be too long or too short.
const MIN_BREATHING_FRAMES: u32 = 30 * FPS;

const PHOTO_FADE_SECONDS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub line: usize,
    /// Counts every appearance inside the loop; used to pick a position.
    pub slot: u32,
    /// 0..=1, before the user's opacity setting.
    pub strength: f32,
}

/// Which photo is on screen, and how far the next one has faded in over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    pub photo: usize,
    pub next: usize,
    /// 0 is only `photo`, 1 is only `next`.
    pub fade: f32,
    /// How far each of the two is through its time on screen.
    pub progress: [f32; 2],
    /// Counts every photo in the loop, so that neighbors can move differently.
    pub turn: u32,
    pub next_turn: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    photos: u32,
    photo_frames: u32,
    lines: usize,
    slot_frames: u32,
    flash_frames: Option<u32>,
    /// Something keeps time in the picture, which a very short loop would bend.
    keeps_time: bool,
    pub loop_frames: u32,
}

impl Schedule {
    pub fn new(picture: &Picture, lines: usize) -> Self {
        let lines = if picture.text_mode == TextMode::Off {
            0
        } else {
            lines
        };
        let frames = |seconds: f32| (seconds * FPS as f32).round().max(1.0) as u32;
        let photos = match picture.backdrop {
            Backdrop::Photos => picture.photos.len() as u32,
            _ => 0,
        };
        // Faint lines go with the photos: one sentence on each.
        let slot_frames = if photos > 0 && picture.text_mode == TextMode::Faint {
            frames(picture.photo_seconds)
        } else {
            frames(picture.every_seconds)
        };
        let cycle = slot_frames * lines.max(1) as u32;
        let shortest = if picture.breathe {
            MIN_BREATHING_FRAMES
        } else {
            MIN_LOOP_FRAMES
        };
        let album = frames(picture.photo_seconds) * photos;
        let loop_frames = if photos > 0 && (lines == 0 || picture.text_mode == TextMode::Faint) {
            // Every photo and every line at least once, always ending on a last photo.
            let for_lines = (lines as u32).div_ceil(photos);
            album * shortest.div_ceil(album).max(for_lines)
        } else if photos > 0 {
            cycle * shortest.max(album).div_ceil(cycle)
        } else if lines == 0 {
            shortest
        } else {
            // Whole word cycles only, so no line is cut off where it repeats.
            cycle * shortest.div_ceil(cycle)
        };
        let flash = (picture.flash_ms / 1000.0 * FPS as f32).round().max(1.0) as u32;
        Self {
            photos,
            photo_frames: frames(picture.photo_seconds),
            lines,
            slot_frames,
            flash_frames: (picture.text_mode == TextMode::Flash)
                .then_some(flash.min(slot_frames / 2).max(1)),
            keeps_time: picture.breathe || picture.color_hz.is_some(),
            loop_frames,
        }
    }

    /// As many whole word cycles as fit in the user's video, at least one.
    /// Capped, so a two-hour film does not mean two hours of drawing.
    pub fn fit_film(&mut self, film_frames: u32) {
        const LONGEST: u32 = 10 * 60 * FPS;
        let film = film_frames.clamp(FPS, LONGEST);
        let film = if self.keeps_time {
            film * MIN_BREATHING_FRAMES.div_ceil(film)
        } else {
            film
        };
        self.loop_frames = if self.lines == 0 {
            film
        } else {
            let cycle = self.slot_frames * self.lines as u32;
            cycle * (film / cycle).max(1)
        };
    }

    /// How long each line has.
    pub fn slot_frames(&self) -> u32 {
        self.slot_frames
    }

    /// The photo for this frame, if there are photos.
    pub fn slide(&self, frame: u32) -> Option<Slide> {
        if self.photos == 0 {
            return None;
        }
        let whole = u64::from(self.loop_frames);
        let rounds = whole / u64::from(self.photo_frames * self.photos);
        let turns = rounds.max(1) * u64::from(self.photos);
        let start = |turn: u64| (whole * turn).div_ceil(turns) as f32;
        let frame = u64::from(frame % self.loop_frames);
        let turn = frame * turns / whole;
        let (into, length) = (frame as f32 - start(turn), start(turn + 1) - start(turn));
        let blend = (PHOTO_FADE_SECONDS * FPS as f32).min(length / 3.0);
        let left = length - into;
        let x = (1.0 - left / blend).clamp(0.0, 1.0);
        Some(Slide {
            photo: (turn % u64::from(self.photos)) as usize,
            next: ((turn + 1) % u64::from(self.photos)) as usize,
            fade: x * x * (3.0 - 2.0 * x),
            progress: [
                (into + blend) / (length + blend),
                (blend - left).max(0.0) / (length + blend),
            ],
            turn: turn as u32,
            next_turn: ((turn + 1) % turns) as u32,
        })
    }

    /// Which line is on screen in this frame, if any.
    pub fn at(&self, frame: u32) -> Option<Shown> {
        if self.lines == 0 {
            return None;
        }
        let frame = frame % self.loop_frames;
        let slot = frame / self.slot_frames;
        let into = frame % self.slot_frames;
        let strength = match self.flash_frames {
            Some(flash) => f32::from(u8::from(into < flash)),
            None => {
                let x = (into as f32 + 0.5) / self.slot_frames as f32;
                let ramp = (x.min(1.0 - x) / 0.25).min(1.0);
                ramp * ramp * (3.0 - 2.0 * ramp)
            }
        };
        (strength > 0.0).then_some(Shown {
            line: slot as usize % self.lines,
            slot,
            strength,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MAX_FLASHES_PER_SECOND;

    fn picture(text_mode: TextMode, every_seconds: f32) -> Picture {
        Picture {
            text_mode,
            every_seconds,
            ..Default::default()
        }
    }

    #[test]
    fn a_loop_always_holds_whole_cycles() {
        for lines in [1, 3, 7, 200] {
            for every in [0.5, 1.7, 5.0, 60.0] {
                let s = Schedule::new(&picture(TextMode::Faint, every), lines);
                assert_eq!(s.loop_frames % (s.slot_frames * lines as u32), 0);
                assert!(s.loop_frames >= MIN_LOOP_FRAMES);
                assert_eq!(s.at(0), s.at(s.loop_frames));
            }
        }
    }

    fn album(photos: usize, text_mode: TextMode, every_seconds: f32) -> Picture {
        Picture {
            backdrop: Backdrop::Photos,
            photos: vec!["a.jpg".into(); photos],
            photo_seconds: 8.0,
            ..picture(text_mode, every_seconds)
        }
    }

    #[test]
    fn every_photo_and_every_line_gets_its_turn() {
        for mode in [TextMode::Off, TextMode::Faint, TextMode::Flash] {
            for (photos, lines) in [(1, 0), (1, 4), (3, 7), (10, 3), (100, 1), (7, 7)] {
                let s = Schedule::new(&album(photos, mode, 1.7), lines);
                let slides: Vec<Slide> = (0..s.loop_frames).filter_map(|f| s.slide(f)).collect();
                assert_eq!(slides.len(), s.loop_frames as usize);
                for photo in 0..photos {
                    let on = slides.iter().filter(|x| x.photo == photo && x.fade == 0.0);
                    assert!(on.count() > 4 * FPS as usize, "{mode:?} {photos} {photo}");
                }
                assert_eq!(slides.last().unwrap().next, 0, "ready to start again");
                let lines = if mode == TextMode::Off { 0 } else { lines };
                let seen: std::collections::HashSet<usize> = (0..s.loop_frames)
                    .filter_map(|f| s.at(f))
                    .map(|shown| shown.line)
                    .collect();
                assert_eq!(seen.len(), lines, "{mode:?} {photos}");
            }
        }
    }

    #[test]
    fn a_photo_moves_and_fades_without_a_jump() {
        let s = Schedule::new(&album(3, TextMode::Off, 5.0), 0);
        for frame in 0..s.loop_frames {
            let (one, two) = (s.slide(frame).unwrap(), s.slide(frame + 1).unwrap());
            if one.turn == two.turn {
                assert!((0.0..0.05).contains(&(two.fade - one.fade)), "{frame}");
                assert!(two.progress[0] - one.progress[0] < 0.01);
            } else {
                assert!(one.fade > 0.95 && two.fade == 0.0, "{frame} {one:?}");
                assert_eq!((one.next, one.next_turn), (two.photo, two.turn));
                assert!((two.progress[0] - one.progress[1]).abs() < 0.01, "{frame}");
            }
        }
    }

    #[test]
    fn every_line_gets_shown() {
        let s = Schedule::new(&picture(TextMode::Flash, 1.0), 40);
        let seen: std::collections::HashSet<_> = (0..s.loop_frames)
            .filter_map(|f| s.at(f))
            .map(|x| x.line)
            .collect();
        assert_eq!(seen.len(), 40);
    }

    #[test]
    fn flashing_never_passes_the_safety_limit_even_across_the_seam() {
        let p = picture(TextMode::Flash, 1.0 / MAX_FLASHES_PER_SECOND);
        let s = Schedule::new(&p, 3);
        let on: Vec<bool> = (0..s.loop_frames * 2).map(|f| s.at(f).is_some()).collect();
        for second in on.windows(FPS as usize) {
            let starts = second.windows(2).filter(|w| !w[0] && w[1]).count();
            assert!(starts as f32 <= MAX_FLASHES_PER_SECOND);
        }
    }

    #[test]
    fn faint_lines_fade_rather_than_jump() {
        let s = Schedule::new(&picture(TextMode::Faint, 4.0), 2);
        let level = |f| s.at(f).map_or(0.0, |x| x.strength);
        for f in 0..s.loop_frames {
            assert!((level(f) - level(f + 1)).abs() < 0.08);
        }
    }

    #[test]
    fn film_loops_use_the_film_but_keep_whole_cycles() {
        let mut s = Schedule::new(&picture(TextMode::Faint, 2.0), 3);
        s.fit_film(1_000);
        assert_eq!(s.loop_frames, 900);
        s.fit_film(5);
        assert_eq!(s.loop_frames, 180);
        let mut quiet = Schedule::new(&picture(TextMode::Off, 2.0), 3);
        quiet.fit_film(777);
        assert_eq!(quiet.loop_frames, 777);
    }

    #[test]
    fn a_short_film_does_not_bend_a_frequency() {
        for film_seconds in [1, 3, 7, 29, 100] {
            let picture = Picture {
                text_mode: TextMode::Off,
                color_hz: Some(0.5),
                ..Default::default()
            };
            let mut s = Schedule::new(&picture, 0);
            s.fit_film(film_seconds * FPS);
            assert_eq!(s.loop_frames % (film_seconds * FPS), 0);
            let seconds = s.loop_frames as f32 / FPS as f32;
            let shown = (seconds * 0.5).round() / seconds;
            assert!((shown - 0.5).abs() < 0.02, "{film_seconds} {shown}");
        }
    }

    #[test]
    fn no_words_means_no_text() {
        assert_eq!(
            Schedule::new(&picture(TextMode::Faint, 5.0), 0).at(10),
            None
        );
        assert_eq!(Schedule::new(&picture(TextMode::Off, 5.0), 9).at(10), None);
    }
}

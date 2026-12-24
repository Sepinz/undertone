//! The picture from the first frame to the last. Usually that is one loop, over
//! and over. A framed movie is a kaleidoscope, then the photos, then the
//! kaleidoscope again.

use super::Shades;
use super::backdrop::Canvas;
use super::photos::mix_in;
use super::renderer::Renderer;
use super::schedule::FPS;
use crate::model::{Backdrop, Picture, TextMode};
use anyhow::Result;

/// How long the kaleidoscope and the photos take to melt into each other.
const MELT: u32 = 2 * FPS;
/// The kaleidoscope never takes longer than this on either side.
const LONGEST_LEAD: u32 = 8 * 60 * FPS;

/// Frames drawn once, then repeated. Parts in a row make up the whole video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub start: u32,
    pub frames: u32,
    pub times: u32,
}

/// When what plays in a framed movie, in frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    total: u32,
    /// How long the kaleidoscope comes first, and one loop of it.
    lead: u32,
    turn: u32,
    /// One round of photos, and how many follow.
    round: u32,
    rounds: u32,
}

impl Plan {
    /// A third each, but the photos get what they need for whole rounds.
    fn new(total: u32, turn: u32, round: u32) -> Self {
        let ideal = total - 2 * (total / 3).min(LONGEST_LEAD);
        let shortest_lead = (total / 6).min(LONGEST_LEAD / 2);
        let room = (total - 2 * shortest_lead).saturating_sub(MELT).max(1);
        let (round, rounds) = if round <= room {
            let wanted = (f64::from(ideal) / f64::from(round)).round() as u32;
            (round, wanted.clamp(1, room / round))
        } else {
            (room, 1)
        };
        let lead = (total.saturating_sub(MELT + round * rounds) / 2).max(MELT);
        // Whole loops first, stretched a little to fit. A lead too short for even
        // one shows the end of a loop, rather than rushing through all of it.
        let (lead, turn) = if lead < turn {
            (lead, turn)
        } else {
            let turns = (f64::from(lead) / f64::from(turn)).round() as u32;
            (lead / turns * turns, lead / turns)
        };
        Self {
            total,
            lead,
            turn,
            round,
            rounds,
        }
    }

    /// When the photos begin to appear.
    pub fn photos_from(&self) -> u32 {
        self.lead
    }

    /// When they begin to go.
    fn photos_to(&self) -> u32 {
        self.photos_from() + MELT + self.round * self.rounds
    }

    fn parts(&self) -> Vec<Part> {
        let part = |start, frames, times| Part {
            start,
            frames,
            times,
        };
        let (from, to) = (self.photos_from(), self.photos_to());
        let rest = self.total.saturating_sub(to + MELT);
        let mut parts = vec![
            part(0, self.lead.min(self.turn), self.lead.div_ceil(self.turn)),
            part(from, MELT, 1),
            part(from + MELT, self.round, self.rounds),
            part(to, MELT, 1),
        ];
        if rest >= self.turn && self.lead >= self.turn {
            // The same loop as at the start.
            parts.push(part(0, self.turn, rest.div_ceil(self.turn)));
        } else if rest > 0 {
            let once = rest.min(self.turn);
            parts.push(part(to + MELT, once, rest.div_ceil(once)));
        }
        parts
    }

    /// How much of the photos is seen, and the frame of the kaleidoscope.
    fn at(&self, frame: u32) -> (f32, u32) {
        let (from, to) = (self.photos_from(), self.photos_to());
        let melted = |since: u32| {
            let x = (since as f32 + 0.5) / MELT as f32;
            (x * x * (3.0 - 2.0 * x)).clamp(0.0, 1.0)
        };
        if frame < from {
            // Ends where a loop ends, so the photos melt in at its beginning.
            let short = self.turn - self.lead.min(self.turn);
            (0.0, (frame + short) % self.turn)
        } else if frame < from + MELT {
            (melted(frame - from), frame - from)
        } else if frame < to {
            (1.0, 0)
        } else if frame < to + MELT {
            // Arrives at its own beginning just as the photos are gone.
            (1.0 - melted(frame - to), self.turn - MELT + (frame - to))
        } else {
            (0.0, (frame - to - MELT) % self.turn)
        }
    }
}

struct Framed {
    kaleidoscope: Renderer,
    plan: Plan,
    scratch: Vec<u8>,
}

pub struct Show {
    main: Renderer,
    framed: Option<Framed>,
    size: (u32, u32),
}

impl Show {
    /// `total` is the length of the whole video, in frames.
    pub fn new(
        picture: &Picture,
        shades: Shades,
        lines: &[&str],
        (width, height): (u32, u32),
        total: u32,
    ) -> Result<Self> {
        let main = Renderer::new(picture, shades, lines, width, height)?;
        let framed = if is_framed(picture) {
            let around = Picture {
                backdrop: Backdrop::Kaleidoscope,
                text_mode: TextMode::Off,
                ..picture.clone()
            };
            let mut kaleidoscope = Renderer::new(&around, shades, &[], width, height)?;
            let plan = Plan::new(total, kaleidoscope.loop_frames(), main.loop_frames());
            kaleidoscope.set_loop(plan.turn);
            Some(Framed {
                kaleidoscope,
                plan,
                scratch: Vec::new(),
            })
        } else {
            None
        };
        Ok(Self {
            main,
            framed,
            size: (width, height),
        })
    }

    pub fn loop_frames(&self) -> u32 {
        self.main.loop_frames()
    }

    pub fn fit_film(&mut self, film_frames: u32) {
        self.main.fit_film(film_frames);
    }

    pub fn reuse(&mut self, old: Self) {
        self.main.reuse(old.main);
    }

    /// What to draw, or nothing for one loop that goes on for ever.
    pub fn parts(&self) -> Option<Vec<Part>> {
        self.framed.as_ref().map(|framed| framed.plan.parts())
    }

    /// The frame to show while nothing plays: a photo rather than what is around it.
    pub fn resting_frame(&self) -> u32 {
        let rest = self.main.resting_frame();
        match &self.framed {
            Some(framed) => framed.plan.photos_from() + rest.max(MELT),
            None => rest,
        }
    }

    pub fn render(&mut self, frame: u32, film: Option<&[u8]>, pixels: &mut [u8]) -> Result<()> {
        let Some(framed) = &mut self.framed else {
            return self.main.render(frame, film, pixels);
        };
        let frame = frame % framed.plan.total;
        let (photos, turn) = framed.plan.at(frame);
        if photos <= 0.0 {
            return framed.kaleidoscope.render(turn, None, pixels);
        }
        self.main
            .render(frame - framed.plan.photos_from(), None, pixels)?;
        if photos >= 1.0 {
            return Ok(());
        }
        framed.scratch.resize(pixels.len(), 0);
        framed
            .kaleidoscope
            .render(turn, None, &mut framed.scratch)?;
        let mut canvas = Canvas {
            width: self.size.0 as usize,
            height: self.size.1 as usize,
            pixels,
            light: [1.0; 3],
        };
        mix_in(&mut canvas, &framed.scratch, 1.0 - photos);
        Ok(())
    }
}

/// Whether the length of the video decides what is seen when.
pub fn is_framed(picture: &Picture) -> bool {
    picture.framed && picture.backdrop == Backdrop::Photos
}

/// Seconds until the photos of a framed movie begin.
pub fn photos_begin_after(picture: &Picture, lines: usize, total: u32) -> f32 {
    use super::schedule::Schedule;
    let around = Picture {
        backdrop: Backdrop::Kaleidoscope,
        text_mode: TextMode::Off,
        ..picture.clone()
    };
    let [turn, round] = [(&around, 0), (picture, lines)]
        .map(|(picture, lines)| Schedule::new(picture, lines).loop_frames);
    Plan::new(total, turn, round).photos_from() as f32 / FPS as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u32 = 60 * FPS;

    #[test]
    fn the_parts_make_up_the_whole_video() {
        for total in [
            450,
            700,
            5 * MINUTE,
            10 * MINUTE + 7,
            23 * MINUTE,
            600 * MINUTE,
        ] {
            for round in [720, 80 * FPS, 400 * FPS, 9000 * FPS] {
                let plan = Plan::new(total, 720, round);
                let mut now = 0;
                for part in plan.parts() {
                    assert!(part.frames > 0);
                    for i in [0, 1, part.frames / 2, part.frames - 1] {
                        for time in [0, part.times.saturating_sub(1)] {
                            let real = now + time * part.frames + i;
                            // The photos start over with every round.
                            let photo = |f: u32| (f - plan.photos_from()) % round;
                            let (seen, drawn) = (plan.at(real), plan.at(part.start + i));
                            assert_eq!(seen, drawn, "{total} {round} {part:?} {i}");
                            if seen.0 > 0.0 {
                                assert_eq!(photo(real), photo(part.start + i));
                            }
                        }
                    }
                    now += part.frames * part.times;
                }
                assert!(now >= total, "{total} {round} {now}");
            }
        }
    }

    #[test]
    fn the_kaleidoscope_never_hurries_or_jumps() {
        for total in (450..40 * MINUTE).step_by(997) {
            let plan = Plan::new(total, 720, 900);
            assert!((480..1080).contains(&plan.turn), "{total} {}", plan.turn);
            let mut last = plan.at(0);
            for frame in 1..total {
                let now = plan.at(frame);
                if last.0 < 1.0 && now.0 < 1.0 {
                    assert_eq!(now.1, (last.1 + 1) % plan.turn, "{total} {frame}");
                }
                last = now;
            }
        }
    }

    #[test]
    fn the_kaleidoscope_takes_a_third_or_eight_minutes() {
        let minutes = |total: u32, round: u32| {
            let plan = Plan::new(total * MINUTE, 720, round);
            plan.photos_from() as f32 / MINUTE as f32
        };
        assert!((minutes(15, MINUTE) - 5.0).abs() < 0.6);
        assert!((minutes(24, MINUTE) - 8.0).abs() < 0.6);
        assert!((minutes(480, MINUTE) - 8.0).abs() < 0.6);
        // Photos that need more time get it from the kaleidoscope.
        assert!((minutes(10, 6 * MINUTE) - 2.0).abs() < 0.1);
    }
}

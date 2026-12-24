//! A sound journey: the sound at the start slowly turns into another one. The
//! project itself holds the start, and this holds the end.

use crate::model::{AmbienceKind, AmbienceLayer, MAX_LAYERS, Project, ToneLayer, ToneMode};
use serde::{Deserialize, Serialize};

/// What can change about a tone along the way. Its character stays the same.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneEnd {
    pub hz: f32,
    pub beat_hz: f32,
    pub volume: f32,
}

impl Default for ToneEnd {
    fn default() -> Self {
        Self::of(&ToneLayer::default())
    }
}

impl ToneEnd {
    pub fn of(tone: &ToneLayer) -> Self {
        Self {
            hz: tone.hz,
            beat_hz: tone.beat_hz,
            volume: tone.volume,
        }
    }

    /// `tone` as it is at the end.
    pub fn applied_to(self, tone: &ToneLayer) -> ToneLayer {
        ToneLayer {
            hz: self.hz,
            beat_hz: self.beat_hz,
            volume: self.volume,
            ..tone.clone()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Journey {
    /// One for each tone of the project, in the same order.
    pub tones: Vec<ToneEnd>,
    pub ambience: Vec<AmbienceLayer>,
    /// How deep the words are at the end. Without it they stay where they are.
    pub depth_db: Option<f32>,
}

/// Everything that changes, as it is at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub tones: Vec<ToneLayer>,
    pub ambience: Vec<AmbienceLayer>,
    /// How far the words are under the sound.
    pub depth_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starter {
    Own,
    IntoSleep,
    WakeUp,
    RainToOcean,
    WordsSink,
}

impl Starter {
    /// Each with a name and an explanation.
    pub const ALL: [(Starter, &'static str, &'static str); 5] = [
        (
            Starter::IntoSleep,
            "Into deep sleep",
            "The tone pulses 10 times a second, then slows down to 2.5 and gets softer",
        ),
        (
            Starter::WakeUp,
            "Wake up gently",
            "Starts slow and soft, then the pulse gets quicker and the sound fuller",
        ),
        (
            Starter::RainToOcean,
            "From rain to ocean",
            "The rain fades away while the waves come in",
        ),
        (
            Starter::WordsSink,
            "Words sink in",
            "You hear your words clearly first, then they slowly hide under the sound",
        ),
        (
            Starter::Own,
            "Make my own",
            "Starts from the sound you have now",
        ),
    ];
}

/// Pitch is heard in ratios, so halfway from 100 to 400 Hz is 200 Hz.
fn blend_hz(from: f32, to: f32, t: f32) -> f32 {
    from * (to / from).powf(t)
}

fn blend(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn volume_of(layers: &[AmbienceLayer], kind: &AmbienceKind) -> f32 {
    let found = layers.iter().find(|layer| layer.kind == *kind);
    found.map_or(0.0, |layer| layer.volume)
}

impl Project {
    /// The sound at a point between the start (0) and the end (1). The layers
    /// and their order are the same at every point.
    pub fn sound_at(&self, t: f32) -> Sound {
        let Some(end) = &self.journey else {
            return Sound {
                tones: self.tones.clone(),
                ambience: self.ambience.clone(),
                depth_db: self.words.depth_db,
            };
        };
        let t = t.clamp(0.0, 1.0);
        let tones = self.tones.iter().enumerate().map(|(i, tone)| {
            let to = end.tones.get(i).copied().unwrap_or(ToneEnd::of(tone));
            ToneLayer {
                hz: blend_hz(tone.hz, to.hz, t),
                beat_hz: blend_hz(tone.beat_hz, to.beat_hz, t),
                volume: blend(tone.volume, to.volume, t),
                ..tone.clone()
            }
        });
        let leaving = self.ambience.iter().map(|layer| AmbienceLayer {
            kind: layer.kind.clone(),
            volume: blend(layer.volume, volume_of(&end.ambience, &layer.kind), t),
        });
        let arriving = end
            .ambience
            .iter()
            .filter(|layer| !self.ambience.iter().any(|a| a.kind == layer.kind))
            .map(|layer| AmbienceLayer {
                kind: layer.kind.clone(),
                volume: layer.volume * t,
            });
        Sound {
            tones: tones.collect(),
            ambience: leaving.chain(arriving).collect(),
            depth_db: blend(
                self.words.depth_db,
                end.depth_db.unwrap_or(self.words.depth_db),
                t,
            ),
        }
    }

    /// Every ambience layer, at the start and at the end.
    pub fn all_ambience(&self) -> impl Iterator<Item = &AmbienceLayer> {
        let end = self.journey.iter().flat_map(|j| &j.ambience);
        self.ambience.iter().chain(end)
    }

    /// Turns the sound of now into a journey.
    pub fn begin_journey(&mut self, starter: Starter) {
        match starter {
            Starter::Own => {}
            Starter::IntoSleep => self.pulse_at(10.0),
            Starter::WakeUp => self.pulse_at(2.5),
            Starter::WordsSink => {
                (self.words.enabled, self.words.silent) = (true, false);
                self.words.depth_db = 2.0;
            }
            Starter::RainToOcean => {
                self.ambience.retain(|a| a.kind != AmbienceKind::Ocean);
                let dry = volume_of(&self.ambience, &AmbienceKind::Rain) <= 0.0;
                if dry {
                    self.ambience.retain(|a| a.kind != AmbienceKind::Rain);
                    self.ambience.truncate(MAX_LAYERS - 1);
                    self.ambience.push(AmbienceLayer {
                        kind: AmbienceKind::Rain,
                        volume: 0.65,
                    });
                }
            }
        }
        let mut end = Journey {
            tones: self.tones.iter().map(ToneEnd::of).collect(),
            ambience: self.ambience.clone(),
            depth_db: None,
        };
        const SOFTER: f32 = 0.6;
        match starter {
            Starter::Own | Starter::WordsSink => {}
            Starter::IntoSleep => {
                for tone in &mut end.tones {
                    (tone.beat_hz, tone.volume) = (2.5, tone.volume * SOFTER);
                }
            }
            Starter::WakeUp => {
                for tone in &mut end.tones {
                    tone.beat_hz = 10.0;
                }
                self.tones.iter_mut().for_each(|t| t.volume *= SOFTER);
                self.ambience.iter_mut().for_each(|a| a.volume *= SOFTER);
            }
            Starter::RainToOcean => {
                for layer in &mut end.ambience {
                    if layer.kind == AmbienceKind::Rain {
                        layer.kind = AmbienceKind::Ocean;
                    }
                }
            }
        }
        if starter == Starter::WordsSink {
            end.depth_db = Some(20.0);
        }
        self.journey = Some(end);
    }

    /// Gives every steady tone a beat, and makes sure there is a tone.
    fn pulse_at(&mut self, beat_hz: f32) {
        if self.tones.is_empty() {
            self.tones.push(ToneLayer {
                hz: 174.0,
                volume: 0.35,
                ..Default::default()
            });
        }
        for tone in &mut self.tones {
            tone.beat_hz = beat_hz;
            if tone.mode == ToneMode::Steady {
                tone.mode = ToneMode::Pulse;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::templates;

    #[test]
    fn a_journey_starts_and_ends_where_it_should() {
        for (_, _, project) in templates() {
            for (starter, name, _) in Starter::ALL {
                let mut p = project.clone();
                p.begin_journey(starter);
                assert_eq!(p.sanitized(), p, "{name}");
                let (start, end) = (p.sound_at(0.0), p.sound_at(1.0));
                assert_eq!(start.tones, p.tones, "{name}");
                assert_eq!(start.ambience.len(), end.ambience.len(), "{name}");
                assert_eq!(start == end, starter == Starter::Own, "{name}");
                let journey = p.journey.clone().unwrap();
                for layer in &journey.ambience {
                    let at_end = volume_of(&end.ambience, &layer.kind);
                    assert!((at_end - layer.volume).abs() < 1e-6, "{name}");
                }
            }
        }
    }

    #[test]
    fn rain_makes_way_for_the_ocean() {
        let mut p = Project::default();
        p.begin_journey(Starter::RainToOcean);
        let both = |t| {
            let now = p.sound_at(t).ambience;
            [AmbienceKind::Rain, AmbienceKind::Ocean].map(|kind| volume_of(&now, &kind))
        };
        assert_eq!(both(0.0), [0.6, 0.0]);
        assert_eq!(both(0.5), [0.3, 0.3]);
        assert_eq!(both(1.0), [0.0, 0.6]);
    }

    #[test]
    fn rain_is_added_when_every_place_is_taken() {
        let layer = |i: usize| AmbienceLayer {
            kind: AmbienceKind::File(format!("C:\\{i}.mp3").into()),
            volume: 0.5,
        };
        let mut p = Project {
            ambience: (0..MAX_LAYERS).map(layer).collect(),
            ..Default::default()
        };
        p.begin_journey(Starter::RainToOcean);
        assert_eq!(p.sanitized(), p);
        assert!(volume_of(&p.sound_at(1.0).ambience, &AmbienceKind::Ocean) > 0.0);
    }

    #[test]
    fn pitch_moves_evenly_and_without_a_journey_nothing_moves() {
        let mut p = Project::default();
        p.tones[0].hz = 100.0;
        assert_eq!(p.sound_at(0.7).tones, p.tones);
        p.begin_journey(Starter::Own);
        p.journey.as_mut().unwrap().tones[0].hz = 400.0;
        assert!((p.sound_at(0.5).tones[0].hz - 200.0).abs() < 0.01);
    }
}

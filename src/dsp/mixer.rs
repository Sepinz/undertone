//! Puts the layers together and tucks the voice under them.

use super::ambience::Ambience;
use super::pcm::{PcmFile, PcmLoop};
use super::tone::Tone;
use super::voice::{Clip, VOICE_RMS, VoiceTrack};
use super::{Glide, NOMINAL_RMS, SR, Stereo, db_to_gain, slider_gain};
use crate::journey::Sound;
use crate::model::{AmbienceKind, Project};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Prepared sound that is too slow to make while playing.
#[derive(Clone, Debug)]
pub struct Assets {
    pub voice: Arc<[Clip]>,
    pub files: Arc<HashMap<PathBuf, PcmFile>>,
}

impl Default for Assets {
    fn default() -> Self {
        Self {
            voice: Arc::from(Vec::new()),
            files: Arc::default(),
        }
    }
}

/// How far the silent voice sits under a normal listening level.
const SILENT_DEPTH_DB: f32 = 18.0;
/// A steady tone barely covers speech, so it counts for less than noise does.
const TONE_COVER: f32 = 0.35;

enum Source {
    Made(Box<Ambience>),
    File(Box<PcmLoop>),
    /// A file that is still being prepared, or missing.
    Waiting(PathBuf),
}

impl Source {
    fn new(kind: &AmbienceKind, files: &HashMap<PathBuf, PcmFile>, seed: u32) -> Self {
        let AmbienceKind::File(path) = kind else {
            return Self::Made(Box::new(Ambience::new(kind.clone(), seed)));
        };
        match files.get(path) {
            Some(pcm) => Self::File(Box::new(PcmLoop::new(pcm.clone()))),
            None => Self::Waiting(path.clone()),
        }
    }

    fn still_fits(&self, kind: &AmbienceKind, files: &HashMap<PathBuf, PcmFile>) -> bool {
        match (self, kind) {
            (Self::Made(made), _) => made.kind() == kind,
            (Self::File(playing), AmbienceKind::File(path)) => {
                files.get(path) == Some(&playing.source)
            }
            (Self::Waiting(old), AmbienceKind::File(path)) => {
                old == path && !files.contains_key(path)
            }
            _ => false,
        }
    }

    fn step(&mut self) -> Stereo {
        match self {
            Self::Made(made) => made.step(),
            Self::File(playing) => playing.step(),
            Self::Waiting(_) => [0.0; 2],
        }
    }
}

/// What the ear gets, for the meters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Levels {
    pub background: f32,
    pub voice: f32,
}

pub struct Mixer {
    project: Project,
    /// The layers as they are at `progress` of the sound journey.
    sound: Sound,
    progress: f32,
    has_background: bool,
    tones: Vec<Tone>,
    ambience: Vec<(Source, Glide)>,
    voice: VoiceTrack,
    /// Slow average power of the sound that covers the voice.
    cover: Glide,
    voice_gain: Glide,
    master: Glide,
    background_gain: Glide,
    solo_voice: bool,
    background_power: Glide,
    voice_power: Glide,
}

impl Mixer {
    pub fn new(project: &Project, assets: &Assets) -> Self {
        let mut mixer = Self {
            project: Project::default(),
            sound: Sound::default(),
            progress: 0.0,
            has_background: false,
            tones: Vec::new(),
            ambience: Vec::new(),
            voice: VoiceTrack::new(assets.voice.clone()),
            cover: Glide::new(0.0, 0.3),
            voice_gain: Glide::new(0.0, 0.05),
            master: Glide::new(0.0, 0.05),
            background_gain: Glide::new(1.0, 0.08),
            solo_voice: false,
            background_power: Glide::new(0.0, 0.2),
            voice_power: Glide::new(0.0, 0.2),
        };
        mixer.update(project, assets);
        mixer
    }

    /// Take in changed settings without restarting layers that did not change.
    pub fn update(&mut self, project: &Project, assets: &Assets) {
        self.project = project.sanitized();
        self.sound = self.project.sound_at(self.progress);
        self.has_background = self.project.has_background();
        self.tones
            .resize_with(self.sound.tones.len(), Tone::default);
        self.ambience.truncate(self.sound.ambience.len());
        for (i, layer) in self.sound.ambience.iter().enumerate() {
            let files = &assets.files;
            let make = || {
                let source = Source::new(&layer.kind, files, i as u32 + 1);
                (source, Glide::new(0.0, 0.08))
            };
            match self.ambience.get(i) {
                None => self.ambience.push(make()),
                Some((source, _)) if !source.still_fits(&layer.kind, files) => {
                    self.ambience[i] = make();
                }
                Some(_) => {}
            }
        }
        self.voice.set_clips(&assets.voice);
    }

    /// Moves a sound journey to this many seconds after its start. Call it
    /// often: the sound only changes when this is called.
    pub fn travel_to(&mut self, seconds: f64) {
        let progress = (seconds / self.project.seconds()).clamp(0.0, 1.0) as f32;
        if self.project.journey.is_some() && progress != self.progress {
            self.sound = self.project.sound_at(progress);
        }
        self.progress = progress;
    }

    pub fn restart_voice(&mut self) {
        self.voice.restart();
    }

    pub fn set_solo_voice(&mut self, solo: bool) {
        self.solo_voice = solo;
    }

    pub fn levels(&self) -> Levels {
        Levels {
            background: self.background_power.value().max(0.0).sqrt(),
            voice: self.voice_power.value().max(0.0).sqrt(),
        }
    }

    pub fn step(&mut self) -> Stereo {
        let mut tones = [0.0f32; 2];
        for (tone, layer) in self.tones.iter_mut().zip(&self.sound.tones) {
            let s = tone.step(layer);
            tones = [tones[0] + s[0], tones[1] + s[1]];
        }
        let mut noise = [0.0f32; 2];
        for ((source, volume), layer) in self.ambience.iter_mut().zip(&self.sound.ambience) {
            let gain = volume.step(slider_gain(layer.volume));
            let s = source.step();
            noise = [noise[0] + s[0] * gain, noise[1] + s[1] * gain];
        }
        let voice = self.hidden_voice(power(noise) + power(tones) * TONE_COVER * TONE_COVER);
        let shown = self
            .background_gain
            .step(if self.solo_voice { 0.0 } else { 1.0 });
        let master = self.master.step(self.project.master);
        let back = [0, 1].map(|c| (noise[c] + tones[c]) * shown);
        self.background_power.step(power(back));
        self.voice_power.step(power(voice));
        soft_limit([0, 1].map(|c| (back[c] + voice[c]) * master))
    }

    fn hidden_voice(&mut self, cover_power: f32) -> Stereo {
        let words = &self.project.words;
        let cover = self.cover.step(cover_power).max(0.0).sqrt();
        let target = if !words.enabled {
            0.0
        } else if self.solo_voice {
            1.0
        } else {
            // With nothing to hide under, measure from a normal listening level.
            let measured = self.has_background && !words.silent;
            let under = if measured { cover } else { NOMINAL_RMS };
            // Nothing covers a silent voice, so the depth line does not count.
            let depth = if words.silent {
                SILENT_DEPTH_DB
            } else {
                self.sound.depth_db
            };
            under / VOICE_RMS * db_to_gain(-depth)
        };
        let gain = self.voice_gain.step(target);
        let silent = words.silent && !self.solo_voice;
        self.voice
            .step(words.layers, words.gap_seconds, silent)
            .map(|s| s * gain)
    }
}

fn power(s: Stereo) -> f32 {
    (s[0] * s[0] + s[1] * s[1]) * 0.5
}

/// Leaves normal levels alone and rounds off anything that would clip. Both
/// ears get the same gain, so the stereo picture never shifts.
pub fn soft_limit(s: Stereo) -> Stereo {
    const KNEE: f32 = 0.65;
    /// About -1.5 dB, which leaves room for MP3 and AAC to overshoot.
    const CEILING: f32 = 0.84;
    let peak = s[0].abs().max(s[1].abs());
    if peak <= KNEE {
        return s;
    }
    let room = CEILING - KNEE;
    let gain = (KNEE + room * ((peak - KNEE) / room).tanh()) / peak;
    s.map(|x| x * gain)
}

/// Fade in at the start and out at the end of an export.
pub fn fade_gain(frame: u64, total: u64, fade_seconds: f32) -> f32 {
    let fade = (f64::from(fade_seconds) * f64::from(SR)).min(total as f64 / 2.0);
    if fade < 1.0 {
        return 1.0;
    }
    let edge = frame.min(total.saturating_sub(frame + 1)) as f64;
    let x = (edge / fade).min(1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::model::{AmbienceLayer, ToneLayer, ToneMode, Words};

    fn speech() -> Assets {
        let samples: Vec<f32> = (0..48_000)
            .map(|i| (std::f32::consts::TAU * 700.0 * i as f32 / SR).sin() * 0.5)
            .collect();
        Assets {
            voice: [Clip::new(&samples)].into(),
            ..Default::default()
        }
    }

    fn project(kind: AmbienceKind, depth_db: f32) -> Project {
        Project {
            tones: vec![],
            ambience: vec![AmbienceLayer { kind, volume: 0.8 }],
            words: Words {
                depth_db,
                gap_seconds: 0.0,
                ..Default::default()
            },
            master: 1.0,
            ..Default::default()
        }
    }

    fn run(mixer: &mut Mixer, seconds: f32) -> Vec<Stereo> {
        (0..(seconds * SR) as usize).map(|_| mixer.step()).collect()
    }

    #[test]
    fn voice_sits_exactly_as_deep_as_asked() {
        for depth in [6.0, 18.0, 30.0] {
            let mut mixer = Mixer::new(&project(AmbienceKind::Pink, depth), &speech());
            run(&mut mixer, 3.0);
            let gaps: Vec<f32> = (0..40)
                .map(|_| {
                    run(&mut mixer, 0.05);
                    let l = mixer.levels();
                    20.0 * (l.background / l.voice).log10()
                })
                .collect();
            let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
            assert!((mean - depth).abs() < 1.0, "asked {depth}, got {mean}");
        }
    }

    #[test]
    fn voice_stays_hidden_when_the_waves_go_quiet() {
        let mut mixer = Mixer::new(&project(AmbienceKind::Ocean, 15.0), &speech());
        run(&mut mixer, 2.0);
        for _ in 0..400 {
            run(&mut mixer, 0.05);
            let l = mixer.levels();
            assert!(l.voice < l.background * 0.6, "the voice surfaced: {l:?}");
        }
    }

    #[test]
    fn works_with_no_background_at_all() {
        let p = Project {
            ambience: vec![],
            ..project(AmbienceKind::Pink, 20.0)
        };
        let mut mixer = Mixer::new(&p, &speech());
        run(&mut mixer, 1.0);
        let level = rms(&channel(&run(&mut mixer, 1.0), 0));
        assert!(level > 0.005 && level < 0.03, "{level}");
    }

    #[test]
    fn everything_at_full_volume_never_clips() {
        let modes = [ToneMode::Steady, ToneMode::Layered, ToneMode::Circling];
        for mode in modes {
            let loud = ToneLayer {
                volume: 1.0,
                mode,
                ..Default::default()
            };
            // Only the first eight sounds play, and the newest is the last.
            let ambience = AmbienceKind::BUILT_IN.into_iter().rev();
            let p = Project {
                tones: vec![loud; 8],
                ambience: ambience
                    .map(|kind| AmbienceLayer { kind, volume: 1.0 })
                    .collect(),
                words: Words {
                    depth_db: 0.0,
                    layers: 4,
                    ..Default::default()
                },
                master: 1.0,
                ..Default::default()
            };
            let out = run(&mut Mixer::new(&p, &speech()), 5.0);
            assert!(out.iter().flatten().all(|s| s.abs() < 0.85), "{mode:?}");
        }
    }

    #[test]
    fn solo_plays_the_voice_clearly_and_nothing_else() {
        let mut mixer = Mixer::new(&project(AmbienceKind::White, 40.0), &speech());
        mixer.set_solo_voice(true);
        run(&mut mixer, 1.0);
        let left = channel(&run(&mut mixer, 1.0), 0);
        assert!(level_at(&left, 700.0) > 0.1);
        assert!(mixer.levels().background < 0.001);
    }

    #[test]
    fn turning_words_off_removes_them() {
        let mut p = project(AmbienceKind::Pink, 0.0);
        p.words.enabled = false;
        let mut mixer = Mixer::new(&p, &speech());
        run(&mut mixer, 1.0);
        assert!(mixer.levels().voice < 1e-6);
    }

    #[test]
    fn updating_unchanged_settings_does_not_restart_the_sound() {
        let (p, assets) = (project(AmbienceKind::Rain, 18.0), speech());
        let mut steady = Mixer::new(&p, &assets);
        let mut updated = Mixer::new(&p, &assets);
        run(&mut steady, 0.5);
        run(&mut updated, 0.5);
        updated.update(&p, &assets);
        assert_eq!(run(&mut steady, 0.1), run(&mut updated, 0.1));
    }

    #[test]
    fn a_journey_changes_pitch_and_ambience_without_a_click() {
        use crate::journey::Starter;
        let mut p = project(AmbienceKind::Rain, 18.0);
        p.words.enabled = false;
        p.minutes = 0.25;
        p.tones = vec![ToneLayer {
            hz: 200.0,
            waveform: crate::model::Waveform::Sine,
            volume: 1.0,
            ..Default::default()
        }];
        p.ambience[0].volume = 0.0;
        p.begin_journey(Starter::Own);
        p.journey.as_mut().unwrap().tones[0].hz = 400.0;
        let mut mixer = Mixer::new(&p, &Assets::default());
        let total = 15 * SR as usize;
        let mut out = Vec::with_capacity(total);
        for frame in 0..total + SR as usize {
            if frame % 256 == 0 {
                mixer.travel_to(frame as f64 / f64::from(SR));
            }
            out.push(mixer.step()[0]);
        }
        let start = &out[4_800..14_400];
        let end = &out[total..];
        assert!(level_at(start, 201.0) > 10.0 * level_at(start, 400.0));
        assert!(level_at(end, 400.0) > 50.0 * level_at(end, 200.0));
        let jump = out.windows(2).map(|w| (w[1] - w[0]).abs());
        assert!(jump.fold(0.0, f32::max) < 0.03);
    }

    #[test]
    fn fades_reach_silence_at_both_ends() {
        assert_eq!(fade_gain(0, 480_000, 2.0), 0.0);
        assert_eq!(fade_gain(479_999, 480_000, 2.0), 0.0);
        assert_eq!(fade_gain(240_000, 480_000, 2.0), 1.0);
        assert_eq!(fade_gain(0, 10, 0.0), 1.0);
        let short = fade_gain(24_000, 48_000, 30.0);
        assert!(short > 0.9, "short clips still reach full volume");
    }
}

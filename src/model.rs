//! Project data: everything the user can change, and nothing else.

use crate::journey::{Journey, ToneEnd};
use crate::visual::schedule::FPS;
use crate::visual::{PALETTES, Shades, tone_color};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf, Prefix};

pub const MIN_HZ: f32 = 20.0;
pub const MAX_HZ: f32 = 2_000.0;
pub const MIN_MINUTES: f32 = 0.25;
pub const MAX_MINUTES: f32 = 600.0;
pub const MAX_LAYERS: usize = 8;
pub const MAX_LINES: usize = 500;
pub const MAX_PHOTOS: usize = 100;
pub const MIN_PHOTO_SECONDS: f32 = 3.0;
pub const MAX_PHOTO_SECONDS: f32 = 20.0;
pub const MAX_LINE_CHARS: usize = 300;
/// Flashing faster than this can trigger seizures, so the app never does it.
pub const MAX_FLASHES_PER_SECOND: f32 = 2.0;
pub const MIN_COLOR_HZ: f32 = 0.5;
/// A video has 30 pictures a second, too few to show anything much faster.
pub const MAX_COLOR_HZ: f32 = 12.0;
pub const MIN_DEPTH_DB: f32 = 0.0;
pub const MAX_DEPTH_DB: f32 = 40.0;

/// Well-known tones people use, with the tradition attached to each.
pub const TONE_PRESETS: &[(f32, &str)] = &[
    (136.1, "Om"),
    (174.0, "Ease"),
    (285.0, "Renewal"),
    (396.0, "Release"),
    (417.0, "Change"),
    (432.0, "Calm"),
    (528.0, "Love"),
    (639.0, "Connection"),
    (741.0, "Clarity"),
    (852.0, "Intuition"),
    (963.0, "Stillness"),
];

/// Beat speeds, named after the brainwave bands they match.
pub const BEAT_PRESETS: &[(f32, &str)] = &[
    (2.5, "Delta, sleep"),
    (6.0, "Theta, drifting"),
    (10.0, "Alpha, relaxed"),
    (18.0, "Beta, alert"),
    (40.0, "Gamma, focus"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Waveform {
    Sine,
    Warm,
    Bowl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToneMode {
    /// One steady tone.
    Steady,
    /// The chosen pitch in the left ear, one beat higher in the right.
    Binaural,
    /// The tone itself pulses, no headphones needed.
    Pulse,
    /// Three pitches in each ear, one beat apart. They beat against each other
    /// within each ear and between the ears. Both have the chosen pitch.
    Layered,
    /// One pitch that reaches the ears at slightly shifting times, as if it
    /// moves around the head.
    Circling,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneLayer {
    pub hz: f32,
    pub mode: ToneMode,
    pub beat_hz: f32,
    pub waveform: Waveform,
    /// 0..=1 slider position.
    pub volume: f32,
}

impl Default for ToneLayer {
    fn default() -> Self {
        Self {
            hz: 432.0,
            mode: ToneMode::Steady,
            beat_hz: 6.0,
            waveform: Waveform::Warm,
            volume: 0.4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmbienceKind {
    Rain,
    Ocean,
    Wind,
    Stream,
    Fire,
    White,
    Pink,
    Brown,
    /// Pink noise that slowly circles from ear to ear.
    Moving,
    File(PathBuf),
}

impl AmbienceKind {
    pub const BUILT_IN: [AmbienceKind; 9] = [
        AmbienceKind::Rain,
        AmbienceKind::Ocean,
        AmbienceKind::Wind,
        AmbienceKind::Stream,
        AmbienceKind::Fire,
        AmbienceKind::Pink,
        AmbienceKind::Brown,
        AmbienceKind::White,
        AmbienceKind::Moving,
    ];

    pub fn label(&self) -> String {
        match self {
            Self::Rain => "Rain".into(),
            Self::Ocean => "Ocean".into(),
            Self::Wind => "Wind".into(),
            Self::Stream => "Stream".into(),
            Self::Fire => "Fire".into(),
            Self::White => "White noise".into(),
            Self::Pink => "Pink noise".into(),
            Self::Brown => "Brown noise".into(),
            Self::Moving => "Moving noise".into(),
            Self::File(path) => path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Your file".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AmbienceLayer {
    pub kind: AmbienceKind,
    pub volume: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VoiceSource {
    /// A Windows voice reads the lines aloud.
    Spoken,
    /// A recording made in the app, or any audio file.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Words {
    pub text: String,
    pub source: VoiceSource,
    /// Windows voice id; empty means the system default.
    pub voice_id: String,
    pub speed: f32,
    pub gap_seconds: f32,
    /// Overlapping copies of the voice, 1..=4.
    pub layers: u8,
    /// How many dB the voice sits under the background.
    pub depth_db: f32,
    /// Shift the voice to a 17.5 kHz carrier.
    pub silent: bool,
    pub enabled: bool,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            text: String::new(),
            source: VoiceSource::Spoken,
            voice_id: String::new(),
            speed: 1.0,
            gap_seconds: 1.5,
            layers: 1,
            depth_db: 18.0,
            silent: false,
            enabled: true,
        }
    }
}

impl Words {
    /// The affirmations: one per non-empty line, cut off if far too long.
    pub fn lines(&self) -> Vec<&str> {
        self.text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(MAX_LINES)
            .map(|l| {
                let end = l.char_indices().nth(MAX_LINE_CHARS);
                end.map_or(l, |(at, _)| &l[..at])
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Backdrop {
    Drift,
    Ripples,
    Stars,
    Kaleidoscope,
    Plain,
    /// The photos in `Picture::photos`, one after another.
    Photos,
    Image(PathBuf),
    Video(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextMode {
    Off,
    /// Lines fade in and out softly.
    Faint,
    /// Lines appear for a split second.
    Flash,
}

/// Fractions of the shorter side of the picture.
pub const MIN_TEXT_SIZE: f32 = 0.02;
pub const MAX_TEXT_SIZE: f32 = 0.2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub backdrop: Backdrop,
    pub palette: usize,
    /// The first tone decides the colors instead of the palette.
    pub tone_color: bool,
    /// The picture slowly brightens and dims, to breathe along with.
    pub breathe: bool,
    /// The color pulses softly this many times a second.
    pub color_hz: Option<f32>,
    pub text_mode: TextMode,
    pub text_opacity: f32,
    /// Fraction of the shorter side of the picture.
    pub text_size: f32,
    pub flash_ms: f32,
    pub every_seconds: f32,
    pub scatter: bool,
    /// Every line gets its own size, around `text_size`.
    pub mix_sizes: bool,
    /// Kept while another backdrop is chosen, so nothing has to be picked twice.
    pub photos: Vec<PathBuf>,
    pub photo_seconds: f32,
    /// A kaleidoscope plays before and after the photos.
    pub framed: bool,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            backdrop: Backdrop::Drift,
            palette: 0,
            tone_color: false,
            breathe: false,
            color_hz: None,
            text_mode: TextMode::Faint,
            text_opacity: 0.25,
            text_size: 0.07,
            flash_ms: 60.0,
            every_seconds: 5.0,
            scatter: false,
            mix_sizes: false,
            photos: Vec::new(),
            photo_seconds: 8.0,
            framed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Mp4,
    M4a,
    Mp3,
    Wav,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Mp4, Format::M4a, Format::Mp3, Format::Wav];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::M4a => "m4a",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "Video (MP4)",
            Self::M4a => "Audio (M4A)",
            Self::Mp3 => "Audio (MP3)",
            Self::Wav => "Audio, full quality (WAV)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameSize {
    Wide1080,
    Wide720,
    Tall,
    Square,
}

impl FrameSize {
    pub const ALL: [FrameSize; 4] = [
        FrameSize::Wide1080,
        FrameSize::Wide720,
        FrameSize::Tall,
        FrameSize::Square,
    ];

    pub fn pixels(self) -> (u32, u32) {
        match self {
            Self::Wide1080 => (1920, 1080),
            Self::Wide720 => (1280, 720),
            Self::Tall => (1080, 1920),
            Self::Square => (1080, 1080),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wide1080 => "Wide 1080p",
            Self::Wide720 => "Wide 720p",
            Self::Tall => "Tall, for phones",
            Self::Square => "Square",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub name: String,
    pub tones: Vec<ToneLayer>,
    pub ambience: Vec<AmbienceLayer>,
    /// The sound at the end, when it changes over the length of the project.
    pub journey: Option<Journey>,
    pub words: Words,
    pub picture: Picture,
    pub minutes: f32,
    pub fade_seconds: f32,
    pub master: f32,
    pub format: Format,
    pub frame_size: FrameSize,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            name: "Untitled".into(),
            tones: vec![ToneLayer::default()],
            ambience: vec![AmbienceLayer {
                kind: AmbienceKind::Rain,
                volume: 0.6,
            }],
            journey: None,
            words: Words::default(),
            picture: Picture::default(),
            minutes: 10.0,
            fade_seconds: 4.0,
            master: 0.8,
            format: Format::Mp4,
            frame_size: FrameSize::Wide1080,
        }
    }
}

/// Clamp that also replaces NaN and infinity, which `f32::clamp` lets through.
fn fit(value: f32, low: f32, high: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(low, high)
    } else {
        fallback
    }
}

fn fit_tone(tone: &ToneLayer) -> ToneLayer {
    ToneLayer {
        hz: fit(tone.hz, MIN_HZ, MAX_HZ, 432.0),
        beat_hz: fit(tone.beat_hz, 0.5, 45.0, 6.0),
        volume: fit(tone.volume, 0.0, 1.0, 0.4),
        ..tone.clone()
    }
}

fn fit_ambience(layers: &[AmbienceLayer]) -> Vec<AmbienceLayer> {
    layers
        .iter()
        .take(MAX_LAYERS)
        .map(|layer| AmbienceLayer {
            volume: fit(layer.volume, 0.0, 1.0, 0.5),
            ..layer.clone()
        })
        .collect()
}

/// On a drive with a letter, like `C:\\`.
fn is_local(path: &Path) -> bool {
    let first = path.components().next();
    let on_drive = matches!(first, Some(Component::Prefix(p))
        if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)));
    on_drive && path.is_absolute()
}

impl Project {
    /// A copy with every number inside its allowed range. Project files are
    /// editable by hand, so nothing read from disk is trusted.
    pub fn sanitized(&self) -> Self {
        let tones: Vec<ToneLayer> = self.tones.iter().take(MAX_LAYERS).map(fit_tone).collect();
        // Exactly one end for each tone.
        let journey = self.journey.as_ref().map(|journey| Journey {
            tones: tones
                .iter()
                .enumerate()
                .map(|(i, tone)| {
                    let end = journey.tones.get(i).copied();
                    let end = end.unwrap_or(ToneEnd::of(tone)).applied_to(tone);
                    ToneEnd::of(&fit_tone(&end))
                })
                .collect(),
            ambience: fit_ambience(&journey.ambience),
            depth_db: journey
                .depth_db
                .map(|db| fit(db, MIN_DEPTH_DB, MAX_DEPTH_DB, 18.0)),
            night: journey.night,
            minutes_before: journey
                .minutes_before
                .map(|minutes| fit(minutes, MIN_MINUTES, MAX_MINUTES, 10.0)),
        });
        let words = Words {
            speed: fit(self.words.speed, 0.5, 3.0, 1.0),
            gap_seconds: fit(self.words.gap_seconds, 0.0, 30.0, 1.5),
            layers: self.words.layers.clamp(1, 4),
            depth_db: fit(self.words.depth_db, MIN_DEPTH_DB, MAX_DEPTH_DB, 18.0),
            ..self.words.clone()
        };
        let p = &self.picture;
        let picture = Picture {
            palette: p.palette % PALETTES.len(),
            text_opacity: fit(p.text_opacity, 0.02, 1.0, 0.25),
            text_size: fit(p.text_size, MIN_TEXT_SIZE, MAX_TEXT_SIZE, 0.07),
            flash_ms: fit(p.flash_ms, 30.0, 500.0, 60.0),
            color_hz: p
                .color_hz
                .map(|hz| fit(hz, MIN_COLOR_HZ, MAX_COLOR_HZ, 10.0)),
            every_seconds: fit(p.every_seconds, 1.0 / MAX_FLASHES_PER_SECOND, 60.0, 5.0),
            backdrop: if p.backdrop == Backdrop::Photos && p.photos.is_empty() {
                Backdrop::Drift
            } else {
                p.backdrop.clone()
            },
            photos: p.photos.iter().take(MAX_PHOTOS).cloned().collect(),
            photo_seconds: fit(p.photo_seconds, MIN_PHOTO_SECONDS, MAX_PHOTO_SECONDS, 8.0),
            ..p.clone()
        };
        Self {
            name: self.name.chars().take(80).collect(),
            tones,
            ambience: fit_ambience(&self.ambience),
            journey,
            words,
            picture,
            minutes: fit(self.minutes, MIN_MINUTES, MAX_MINUTES, 10.0),
            fade_seconds: fit(self.fade_seconds, 0.0, 30.0, 4.0),
            master: fit(self.master, 0.0, 1.0, 0.8),
            ..self.clone()
        }
    }

    /// A copy without files that live on another computer or have no full path.
    pub fn with_local_files_only(&self) -> Self {
        let mut safe = self.clone();
        let end = safe.journey.as_mut().map(|journey| &mut journey.ambience);
        for layers in [Some(&mut safe.ambience), end].into_iter().flatten() {
            layers.retain(|layer| !matches!(&layer.kind, AmbienceKind::File(p) if !is_local(p)));
        }
        if matches!(&safe.words.source, VoiceSource::File(p) if !is_local(p)) {
            safe.words.source = VoiceSource::Spoken;
        }
        if matches!(&safe.picture.backdrop, Backdrop::Image(p) | Backdrop::Video(p) if !is_local(p))
        {
            safe.picture.backdrop = Backdrop::Drift;
        }
        safe.picture.photos.retain(|path| is_local(path));
        if safe.picture.photos.is_empty() && safe.picture.backdrop == Backdrop::Photos {
            safe.picture.backdrop = Backdrop::Drift;
        }
        safe
    }

    /// How many frames the video has.
    pub fn picture_frames(&self) -> u32 {
        (self.seconds() * f64::from(FPS)).ceil().max(1.0) as u32
    }

    /// The colors of the picture.
    pub fn shades(&self) -> Shades {
        match self.tones.first() {
            Some(tone) if self.picture.tone_color => tone_color::shades(tone.hz),
            _ => PALETTES[self.picture.palette % PALETTES.len()].colors,
        }
    }

    /// The speed for the color that follows the sound: the beat of the first tone,
    /// or else the tone itself, lowered by octaves until a screen can show it.
    pub fn color_hz_from_sound(&self) -> Option<f32> {
        let tone = self.tones.first()?;
        if tone.mode != ToneMode::Steady && (MIN_COLOR_HZ..=MAX_COLOR_HZ).contains(&tone.beat_hz) {
            return Some(tone.beat_hz);
        }
        let octaves = (tone.hz / MAX_COLOR_HZ).log2().ceil().max(0.0);
        Some(tone.hz / octaves.exp2())
    }

    pub fn seconds(&self) -> f64 {
        f64::from(self.minutes) * 60.0
    }

    pub fn has_background(&self) -> bool {
        self.master > 0.0
            && (self.tones.iter().any(|t| t.volume > 0.0)
                || self
                    .journey
                    .iter()
                    .flat_map(|j| &j.tones)
                    .any(|t| t.volume > 0.0)
                || self.all_ambience().any(|a| a.volume > 0.0))
    }

    /// A safe file name made from the project name.
    pub fn file_stem(&self) -> String {
        let cleaned: String = self
            .name
            .chars()
            .map(|c| {
                if c.is_control() || "<>:\"/\\|?*".contains(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let trimmed = cleaned.trim().trim_end_matches('.').trim();
        if trimmed.is_empty() {
            "Untitled".into()
        } else {
            trimmed.into()
        }
    }
}

/// A name, what it is, and the project itself.
pub type Start = (&'static str, &'static str, Project);

/// Ready-made starting points.
pub fn templates() -> Vec<Start> {
    let tone = |hz, mode, beat_hz, volume| ToneLayer {
        hz,
        mode,
        beat_hz,
        volume,
        ..Default::default()
    };
    let amb = |kind, volume| AmbienceLayer { kind, volume };
    let make = |name: &str, tones, ambience, text: &str, backdrop, palette, minutes| Project {
        name: name.into(),
        tones,
        ambience,
        words: Words {
            text: text.into(),
            ..Default::default()
        },
        picture: Picture {
            backdrop,
            palette,
            ..Default::default()
        },
        minutes,
        ..Default::default()
    };
    vec![
        (
            "Deep sleep",
            "Ocean, a low 174 Hz, slow delta beat",
            make(
                "Deep sleep",
                vec![tone(174.0, ToneMode::Binaural, 2.5, 0.35)],
                vec![
                    amb(AmbienceKind::Ocean, 0.7),
                    amb(AmbienceKind::Brown, 0.25),
                ],
                "I am safe\nMy body is heavy and warm\nI let go of today\nSleep comes easily to me",
                Backdrop::Stars,
                1,
                60.0,
            ),
        ),
        (
            "Calm",
            "Rain with a warm 432 Hz",
            make(
                "Calm",
                vec![tone(432.0, ToneMode::Steady, 6.0, 0.35)],
                vec![amb(AmbienceKind::Rain, 0.65)],
                "I breathe slowly\nI am calm\nI have time\nThis moment is enough",
                Backdrop::Drift,
                0,
                15.0,
            ),
        ),
        (
            "Confidence",
            "528 Hz over a running stream",
            make(
                "Confidence",
                vec![tone(528.0, ToneMode::Steady, 10.0, 0.3)],
                vec![amb(AmbienceKind::Stream, 0.65)],
                "I trust myself\nI speak clearly\nI finish what I start\nI belong here",
                Backdrop::Ripples,
                2,
                10.0,
            ),
        ),
        (
            "Focus",
            "Brown noise with a gentle pulse",
            make(
                "Focus",
                vec![tone(200.0, ToneMode::Pulse, 18.0, 0.25)],
                vec![amb(AmbienceKind::Brown, 0.7)],
                "I do one thing at a time\nMy mind is clear\nI enjoy deep work",
                Backdrop::Plain,
                3,
                25.0,
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_repairs_hostile_numbers() {
        let mut p = Project::default();
        p.tones[0].hz = f32::NAN;
        p.tones[0].volume = 99.0;
        p.words.layers = 200;
        p.words.depth_db = -50.0;
        p.picture.every_seconds = 0.001;
        p.picture.color_hz = Some(500.0);
        p.picture.palette = 9_999;
        p.picture.backdrop = Backdrop::Photos;
        p.picture.photo_seconds = 0.0;
        p.minutes = f32::INFINITY;
        p.tones = vec![p.tones[0].clone(); 100];
        let s = p.sanitized();
        assert_eq!(s.tones.len(), MAX_LAYERS);
        assert_eq!(s.tones[0].hz, 432.0);
        assert_eq!(s.tones[0].volume, 1.0);
        assert_eq!(s.words.layers, 4);
        assert_eq!(s.words.depth_db, MIN_DEPTH_DB);
        assert!(1.0 / s.picture.every_seconds <= MAX_FLASHES_PER_SECOND);
        assert_eq!(s.picture.color_hz, Some(MAX_COLOR_HZ));
        assert!(s.picture.palette < PALETTES.len());
        assert_eq!(s.picture.backdrop, Backdrop::Drift, "no photos to show");
        assert_eq!(s.picture.photo_seconds, MIN_PHOTO_SECONDS);
        assert_eq!(s.minutes, 10.0);
    }

    #[test]
    fn a_hostile_journey_is_repaired_too() {
        let end = ToneEnd {
            hz: 0.0,
            beat_hz: f32::NAN,
            volume: 7.0,
        };
        let far = AmbienceLayer {
            kind: AmbienceKind::File(r"\\evil\share\a.mp3".into()),
            volume: -1.0,
        };
        let p = Project {
            tones: vec![ToneLayer::default(); 2],
            journey: Some(Journey {
                depth_db: Some(f32::NAN),
                tones: vec![end],
                ambience: vec![far; 50],
                night: true,
                minutes_before: Some(f32::INFINITY),
            }),
            ..Default::default()
        };
        let s = p.sanitized().with_local_files_only();
        let journey = s.journey.unwrap();
        assert_eq!(journey.depth_db, Some(18.0));
        let before = journey.minutes_before.unwrap();
        assert!((MIN_MINUTES..=MAX_MINUTES).contains(&before));
        assert_eq!(journey.tones.len(), 2);
        let first = journey.tones[0];
        assert_eq!([first.hz, first.beat_hz, first.volume], [MIN_HZ, 6.0, 1.0]);
        assert_eq!(journey.tones[1], ToneEnd::default());
        assert!(journey.ambience.is_empty(), "no files from other computers");
    }

    #[test]
    fn lines_skip_blanks_and_trim() {
        let w = Words {
            text: "  I am calm \r\n\n\t\nJeg er trygg på meg selv".into(),
            ..Default::default()
        };
        assert_eq!(w.lines(), vec!["I am calm", "Jeg er trygg på meg selv"]);
    }

    #[test]
    fn projects_survive_a_round_trip_and_missing_fields() {
        for (_, _, p) in templates() {
            let json = serde_json::to_string(&p).unwrap();
            assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), p);
            assert_eq!(p.sanitized(), p, "templates must already be valid");
        }
        let p: Project = serde_json::from_str(r#"{"name":"Old file"}"#).unwrap();
        assert_eq!(p.name, "Old file");
        assert_eq!(p.minutes, 10.0);
    }

    #[test]
    fn file_stem_is_always_a_legal_name() {
        let named = |n: &str| {
            Project {
                name: n.into(),
                ..Default::default()
            }
            .file_stem()
        };
        assert_eq!(named("a/b:c"), "a b c");
        assert_eq!(named("..."), "Untitled");
        assert_eq!(named("  "), "Untitled");
    }

    #[test]
    fn the_color_follows_the_sound() {
        let mut p = Project::default();
        for (hz, want) in [(432.0, 6.75), (528.0, 8.25), (20.0, 10.0), (2000.0, 7.8125)] {
            p.tones = vec![ToneLayer {
                hz,
                ..Default::default()
            }];
            assert_eq!(p.color_hz_from_sound(), Some(want));
        }
        p.tones[0].mode = ToneMode::Binaural;
        p.tones[0].beat_hz = 4.0;
        assert_eq!(p.color_hz_from_sound(), Some(4.0));
        p.tones.clear();
        assert_eq!(p.color_hz_from_sound(), None);
    }

    #[test]
    fn background_detection() {
        let mut p = Project::default();
        assert!(p.has_background());
        p.tones.clear();
        p.ambience[0].volume = 0.0;
        assert!(!p.has_background());
    }
}

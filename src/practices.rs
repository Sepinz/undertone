//! The recipes of docs/GUIDE.md, ready to play.

use crate::journey::{Journey, ToneEnd};
use crate::model::{
    AmbienceKind, AmbienceLayer, Backdrop, Picture, Project, Start, TextMode, ToneLayer, ToneMode,
    Waveform, Words, templates,
};

const OM_HZ: f32 = 136.1;
/// The words are noticed, but not every one of them.
const FAINT_DB: f32 = 12.0;
const HIDDEN_DB: f32 = 20.0;

// Places in the list of palettes.
const TIDE: usize = 0;
const NIGHT: usize = 1;
const EMBER: usize = 2;
const MOSS: usize = 3;
const DAWN: usize = 4;
const INK: usize = 5;

struct Chakra {
    name: &'static str,
    about: &'static str,
    hz: f32,
    palette: usize,
    sentence: &'static str,
}

/// From the base of the spine to the top of the head.
const CHAKRAS: [Chakra; 7] = [
    Chakra {
        name: "Root chakra",
        about: "396 Hz. Base of the spine, hum LAM",
        hz: 396.0,
        palette: EMBER,
        sentence: "I am safe and steady",
    },
    Chakra {
        name: "Sacral chakra",
        about: "417 Hz. Below the navel, hum VAM",
        hz: 417.0,
        palette: EMBER,
        sentence: "I let myself feel and create",
    },
    Chakra {
        name: "Solar plexus chakra",
        about: "528 Hz. Above the navel, hum RAM",
        hz: 528.0,
        palette: DAWN,
        sentence: "I can do what I choose",
    },
    Chakra {
        name: "Heart chakra",
        about: "639 Hz. Middle of the chest, hum YAM",
        hz: 639.0,
        palette: MOSS,
        sentence: "I give and receive love",
    },
    Chakra {
        name: "Throat chakra",
        about: "741 Hz. The throat, hum HAM",
        hz: 741.0,
        palette: TIDE,
        sentence: "I say what is true for me",
    },
    Chakra {
        name: "Third eye chakra",
        about: "852 Hz. Between the eyebrows, hum OM",
        hz: 852.0,
        palette: NIGHT,
        sentence: "I see clearly",
    },
    Chakra {
        name: "Crown chakra",
        about: "963 Hz. Top of the head, silence or OM",
        hz: 963.0,
        palette: INK,
        sentence: "I am part of something larger",
    },
];

fn tone(hz: f32, waveform: Waveform, volume: f32) -> ToneLayer {
    ToneLayer {
        hz,
        mode: ToneMode::Steady,
        waveform,
        volume,
        ..Default::default()
    }
}

fn binaural(hz: f32, beat_hz: f32) -> ToneLayer {
    ToneLayer {
        mode: ToneMode::Binaural,
        beat_hz,
        ..tone(hz, Waveform::Warm, 0.35)
    }
}

fn ambience(kind: AmbienceKind, volume: f32) -> Vec<AmbienceLayer> {
    vec![AmbienceLayer { kind, volume }]
}

fn words(lines: &[&str], gap_seconds: f32) -> Words {
    Words {
        text: lines.join("\n"),
        gap_seconds,
        depth_db: FAINT_DB,
        ..Default::default()
    }
}

/// A picture to breathe along with.
fn breathing(backdrop: Backdrop, palette: usize) -> Picture {
    Picture {
        backdrop,
        palette,
        breathe: true,
        ..Default::default()
    }
}

/// Lets the first tone change on the way. Everything else stays as it is.
fn first_tone_becomes(project: Project, change: impl FnOnce(ToneEnd) -> ToneEnd) -> Project {
    let mut change = Some(change);
    let tones = project.tones.iter().map(|tone| {
        let end = ToneEnd::of(tone);
        change.take().map_or(end, |change| change(end))
    });
    let journey = Journey {
        tones: tones.collect(),
        ambience: project.ambience.clone(),
        ..Default::default()
    };
    Project {
        journey: Some(journey),
        ..project
    }
}

fn healing() -> Project {
    let start = Project {
        name: "Healing and rest".into(),
        tones: vec![ToneLayer {
            volume: 0.25,
            ..binaural(285.0, 10.0)
        }],
        ambience: ambience(AmbienceKind::Ocean, 0.6),
        words: words(
            &[
                "My body knows how to rest",
                "Each breath makes more room",
                "I let my shoulders go",
                "I give my body time",
                "I am kind to the part that hurts",
                "I am looked after",
            ],
            3.0,
        ),
        picture: breathing(Backdrop::Drift, MOSS),
        minutes: 20.0,
        ..Default::default()
    };
    first_tone_becomes(start, |end| ToneEnd {
        beat_hz: 6.0,
        ..end
    })
}

/// A singing bowl over a low Om, the floor to stand on.
fn bowl_over_om(hz: f32) -> Vec<ToneLayer> {
    vec![
        tone(hz, Waveform::Bowl, 0.2),
        tone(OM_HZ, Waveform::Warm, 0.25),
    ]
}

fn chakra_round() -> Project {
    let [root, .., crown] = &CHAKRAS;
    let start = Project {
        name: "Chakra round".into(),
        tones: bowl_over_om(root.hz),
        ambience: ambience(AmbienceKind::Stream, 0.4),
        words: words(&CHAKRAS.each_ref().map(|chakra| chakra.sentence), 3.0),
        picture: breathing(Backdrop::Kaleidoscope, DAWN),
        minutes: 21.0,
        ..Default::default()
    };
    first_tone_becomes(start, |end| ToneEnd {
        hz: crown.hz,
        ..end
    })
}

fn one_chakra(chakra: &Chakra) -> Project {
    Project {
        name: chakra.name.into(),
        tones: bowl_over_om(chakra.hz),
        ambience: ambience(AmbienceKind::Stream, 0.4),
        // A single sentence needs more room around it.
        words: words(&[chakra.sentence], 8.0),
        picture: breathing(Backdrop::Ripples, chakra.palette),
        minutes: 12.0,
        ..Default::default()
    }
}

fn centered_again() -> Project {
    Project {
        name: "Centered again".into(),
        tones: bowl_over_om(CHAKRAS[0].hz),
        ambience: ambience(AmbienceKind::Brown, 0.65),
        words: words(
            &[
                "I am here",
                "My feet are on the floor",
                "I am safe and steady",
            ],
            5.0,
        ),
        picture: breathing(Backdrop::Drift, EMBER),
        minutes: 10.0,
        ..Default::default()
    }
}

fn third_eye() -> Project {
    let start = Project {
        name: "Third eye".into(),
        tones: vec![binaural(OM_HZ, 10.0), tone(852.0, Waveform::Bowl, 0.12)],
        ambience: ambience(AmbienceKind::Moving, 0.3),
        words: words(
            &[
                "I see clearly",
                "I trust what I notice",
                "My mind is quiet and awake",
                "Pictures come by themselves",
                "I look with calm eyes",
            ],
            3.0,
        ),
        picture: Picture {
            // Nothing to read while gazing.
            text_mode: TextMode::Off,
            ..breathing(Backdrop::Stars, NIGHT)
        },
        minutes: 20.0,
        ..Default::default()
    };
    first_tone_becomes(start, |end| ToneEnd {
        beat_hz: 6.0,
        ..end
    })
}

fn way_down() -> Project {
    let start = Project {
        name: "Out of body, the way down".into(),
        tones: vec![binaural(174.0, 10.0)],
        ambience: ambience(AmbienceKind::Pink, 0.4),
        words: words(
            &[
                "My body falls asleep",
                "My mind stays awake",
                "I am safe",
                "I am calm when it begins",
                "I float up easily",
                "I remember everything",
            ],
            3.0,
        ),
        picture: Picture {
            backdrop: Backdrop::Stars,
            palette: NIGHT,
            ..Default::default()
        },
        minutes: 30.0,
        // Sound only, so that no screen lights up the room.
        format: crate::model::Format::M4a,
        ..Default::default()
    };
    let project = first_tone_becomes(start, |end| ToneEnd {
        beat_hz: 4.0,
        ..end
    });
    let journey = project.journey.map(|journey| Journey {
        depth_db: Some(HIDDEN_DB),
        ..journey
    });
    Project { journey, ..project }
}

fn quiet_one() -> Project {
    let louder = way_down();
    Project {
        name: "Out of body, the quiet one".into(),
        tones: vec![binaural(174.0, 4.0)],
        words: words(&["I stay aware", "I float up"], 6.0),
        master: louder.master / 2.0,
        ..louder
    }
}

/// The recipes, in the order of the guide.
pub fn practices() -> Vec<Start> {
    vec![
        (
            "Healing and rest",
            "285 Hz and ocean, with a beat that slows down. 20 minutes, use headphones",
            healing(),
        ),
        (
            "Chakra round",
            "Slides from the root at 396 Hz up to the crown at 963 Hz. 21 minutes",
            chakra_round(),
        ),
        (
            "Centered again",
            "396 Hz and a low Om over brown noise, to come back down. 10 minutes",
            centered_again(),
        ),
        (
            "Third eye",
            "A low Om with a beat that slows down, and 852 Hz. 20 minutes, use headphones",
            third_eye(),
        ),
        (
            "Out of body, the way down",
            "The beat slows down while your words sink away. 30 minutes, use headphones",
            way_down(),
        ),
        (
            "Out of body, the quiet one",
            "Softer, for early in the morning. 30 minutes, use headphones",
            quiet_one(),
        ),
    ]
}

/// One for each chakra, from the root to the crown.
pub fn chakras() -> Vec<Start> {
    CHAKRAS
        .iter()
        .map(|chakra| (chakra.name, chakra.about, one_chakra(chakra)))
        .collect()
}

/// Everything the app itself offers to start from.
pub fn all_starts() -> impl Iterator<Item = Start> {
    templates().into_iter().chain(practices()).chain(chakras())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual::PALETTES;
    use std::collections::HashSet;

    const GUIDE: &str = include_str!("../docs/GUIDE.md");

    fn find(name: &str) -> Project {
        all_starts().find(|start| start.0 == name).unwrap().2
    }

    #[test]
    fn every_start_is_valid_and_has_its_own_name() {
        let mut names = HashSet::new();
        for (name, about, project) in all_starts() {
            assert_eq!(project.sanitized(), project, "{name}");
            assert_eq!(project.name, name);
            assert_eq!(project.file_stem(), name, "also as a file");
            assert!(names.insert(name) && !about.is_empty(), "{name}");
            assert_eq!(project.picture.color_hz, None, "nothing flickers");
            let json = serde_json::to_string(&project).unwrap();
            assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
        }
        assert_eq!(names.len(), 4 + 6 + 7);
    }

    #[test]
    fn the_chakras_are_the_ones_in_the_guide() {
        for chakra in &CHAKRAS {
            let place = chakra.name.trim_end_matches(" chakra");
            let start = format!("| {place} |");
            let row = GUIDE.lines().find(|line| line.starts_with(&start));
            let row = row.unwrap_or_else(|| panic!("{place} is not in the guide"));
            let palette = PALETTES[chakra.palette].name;
            for part in [&chakra.hz.to_string(), palette, chakra.sentence] {
                assert!(row.contains(part), "{place}: {part}");
            }
        }
    }

    #[test]
    fn the_sentences_are_the_ones_in_the_guide() {
        let whole = |line: &str| {
            let quoted = format!("\"{line}\"");
            GUIDE
                .lines()
                .any(|l| l.trim() == line || l.contains(&quoted))
                || CHAKRAS.iter().any(|chakra| chakra.sentence == line)
        };
        for (name, _, project) in practices() {
            // The guide leaves these to the reader.
            if name == "Centered again" {
                continue;
            }
            for line in project.words.lines() {
                assert!(whole(line), "{name}: {line}");
            }
        }
    }

    /// (name, minutes, backdrop, palette, ambience and its volume)
    type Setting = (&'static str, f32, Backdrop, &'static str, AmbienceKind, f32);

    #[test]
    fn the_settings_are_the_ones_in_the_guide() {
        use AmbienceKind::*;
        let settings: [Setting; 5] = [
            (
                "Healing and rest",
                20.0,
                Backdrop::Drift,
                "Moss",
                Ocean,
                0.6,
            ),
            (
                "Chakra round",
                21.0,
                Backdrop::Kaleidoscope,
                "Dawn",
                Stream,
                0.4,
            ),
            ("Third eye", 20.0, Backdrop::Stars, "Night", Moving, 0.3),
            (
                "Out of body, the way down",
                30.0,
                Backdrop::Stars,
                "Night",
                Pink,
                0.4,
            ),
            ("Heart chakra", 12.0, Backdrop::Ripples, "Moss", Stream, 0.4),
        ];
        for (name, minutes, backdrop, palette, kind, volume) in settings {
            let project = find(name);
            assert_eq!(project.minutes, minutes, "{name}");
            assert_eq!(project.picture.backdrop, backdrop, "{name}");
            assert_eq!(PALETTES[project.picture.palette].name, palette, "{name}");
            assert_eq!(project.ambience, ambience(kind, volume), "{name}");
        }
        let tones = |name| {
            let tones = find(name).tones.into_iter();
            tones
                .map(|tone| (tone.hz, tone.waveform, tone.volume))
                .collect::<Vec<_>>()
        };
        let om = (136.1, Waveform::Warm, 0.25);
        assert_eq!(tones("Healing and rest"), [(285.0, Waveform::Warm, 0.25)]);
        assert_eq!(tones("Chakra round"), [(396.0, Waveform::Bowl, 0.2), om]);
        assert_eq!(tones("Heart chakra"), [(639.0, Waveform::Bowl, 0.2), om]);
        assert_eq!(
            tones("Third eye"),
            [(136.1, Waveform::Warm, 0.35), (852.0, Waveform::Bowl, 0.12)]
        );
        assert_eq!(find("Third eye").picture.text_mode, TextMode::Off);
    }

    #[test]
    fn the_round_slides_from_root_to_crown_over_a_steady_om() {
        let round = find("Chakra round");
        for (t, hz) in [(0.0, 396.0), (1.0, 963.0)] {
            let sound = round.sound_at(t);
            assert!((sound.tones[0].hz - hz).abs() < 0.01, "{t}");
            assert_eq!(sound.tones[1], round.tones[1], "{t}");
            assert_eq!(sound.ambience, round.ambience, "{t}");
        }
    }

    #[test]
    fn the_beats_slow_down_and_nothing_else_changes() {
        for (name, from, to) in [
            ("Healing and rest", 10.0, 6.0),
            ("Third eye", 10.0, 6.0),
            ("Out of body, the way down", 10.0, 4.0),
            ("Out of body, the quiet one", 4.0, 4.0),
        ] {
            let project = find(name);
            let (start, end) = (project.sound_at(0.0), project.sound_at(1.0));
            assert_eq!(start.tones[0].mode, ToneMode::Binaural, "{name}");
            assert_eq!(start.tones[0].beat_hz, from, "{name}");
            assert!((end.tones[0].beat_hz - to).abs() < 0.001, "{name}");
            assert_eq!(start.tones[0].hz, end.tones[0].hz, "{name}");
            assert_eq!(start.tones[1..], end.tones[1..], "{name}");
            assert_eq!(start.ambience, end.ambience, "{name}");
        }
    }

    #[test]
    fn the_words_sink_out_of_hearing_on_the_way_down() {
        let down = find("Out of body, the way down");
        assert_eq!(down.sound_at(0.0).depth_db, FAINT_DB);
        assert_eq!(down.sound_at(1.0).depth_db, HIDDEN_DB);
        assert_eq!(find("Out of body, the quiet one").master, down.master / 2.0);
    }
}

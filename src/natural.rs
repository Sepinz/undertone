//! The natural voices, which can be downloaded (see `voice_pack`). A small
//! separate program speaks them on this computer, one line at a time.

use crate::dsp::{SAMPLE_RATE, resample::resample};
use crate::job::{Job, hidden};
use crate::speech::{read_wav, trim_silence};
use crate::voice_pack::{self, Pack};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct Natural {
    /// Kept in projects. It never looks like the id of a Windows voice.
    pub id: &'static str,
    pub name: &'static str,
    pub pack: Pack,
    /// Its number inside the pack.
    number: u32,
    british: bool,
}

const fn voice(id: &'static str, name: &'static str, pack: Pack, number: u32) -> Natural {
    Natural {
        id,
        name,
        pack,
        number,
        british: false,
    }
}

const fn british(id: &'static str, name: &'static str, pack: Pack, number: u32) -> Natural {
    Natural {
        british: true,
        ..voice(id, name, pack, number)
    }
}

pub const VOICES: &[Natural] = &[
    voice("kokoro:heart", "Heart, warm woman", Pack::Kokoro, 3),
    voice("kokoro:bella", "Bella, bright woman", Pack::Kokoro, 2),
    voice("kokoro:nicole", "Nicole, whispering woman", Pack::Kokoro, 6),
    british("kokoro:emma", "Emma, British woman", Pack::Kokoro, 21),
    voice("kokoro:michael", "Michael, calm man", Pack::Kokoro, 16),
    voice("kokoro:fenrir", "Fenrir, strong man", Pack::Kokoro, 14),
    british("kokoro:george", "George, British man", Pack::Kokoro, 26),
    voice("kitten:bella", "Bella, light woman", Pack::Kitten, 1),
    voice("kitten:luna", "Luna, soft woman", Pack::Kitten, 3),
    voice("kitten:rosie", "Rosie, clear woman", Pack::Kitten, 5),
    voice("kitten:jasper", "Jasper, light man", Pack::Kitten, 0),
    voice("kitten:bruno", "Bruno, deep man", Pack::Kitten, 2),
    voice("kitten:hugo", "Hugo, clear man", Pack::Kitten, 4),
];

impl PartialEq for Natural {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Natural {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id)
    }
}

/// The voice with this id, downloaded or not.
pub fn find(id: &str) -> Option<&'static Natural> {
    VOICES.iter().find(|voice| voice.id == id)
}

/// The voice with this id, if it is ready to speak.
pub fn ready(id: &str) -> Option<&'static Natural> {
    find(id).filter(|voice| voice_pack::is_installed(voice.pack))
}

/// Writes a line the way the voice program takes it: plain English letters.
/// `None` when it cannot say the whole line.
fn plain(line: &str) -> Option<String> {
    let mut text = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '\u{20}'..='\u{7e}' => text.push(c),
            '‘' | '’' | '´' => text.push('\''),
            '“' | '”' | '«' | '»' => text.push('"'),
            '–' | '—' => text.push_str(" - "),
            '…' => text.push_str("..."),
            'à'..='ã' | 'å' | 'ā' | 'ă' | 'ą' => text.push('a'),
            'À'..='Ã' | 'Å' | 'Ā' | 'Ă' | 'Ą' => text.push('A'),
            'ä' | 'æ' => text.push_str("ae"),
            'Ä' | 'Æ' => text.push_str("Ae"),
            'ç' | 'ć' | 'č' => text.push('c'),
            'Ç' | 'Ć' | 'Č' => text.push('C'),
            'ď' | 'đ' | 'ð' => text.push('d'),
            'Ď' | 'Đ' | 'Ð' => text.push('D'),
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => text.push('e'),
            'È'..='Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => text.push('E'),
            'ğ' => text.push('g'),
            'Ğ' => text.push('G'),
            'ì'..='ï' | 'ī' | 'ı' => text.push('i'),
            'Ì'..='Ï' | 'Ī' | 'İ' => text.push('I'),
            'ł' => text.push('l'),
            'Ł' => text.push('L'),
            'ñ' | 'ń' | 'ň' => text.push('n'),
            'Ñ' | 'Ń' | 'Ň' => text.push('N'),
            'ò'..='õ' | 'ø' | 'ō' | 'ő' => text.push('o'),
            'Ò'..='Õ' | 'Ø' | 'Ō' | 'Ő' => text.push('O'),
            'ö' | 'œ' => text.push_str("oe"),
            'Ö' | 'Œ' => text.push_str("Oe"),
            'ř' => text.push('r'),
            'Ř' => text.push('R'),
            'ś' | 'š' | 'ş' | 'ș' => text.push('s'),
            'Ś' | 'Š' | 'Ş' | 'Ș' => text.push('S'),
            'ß' => text.push_str("ss"),
            'ť' | 'ţ' | 'ț' => text.push('t'),
            'Ť' | 'Ţ' | 'Ț' => text.push('T'),
            'þ' => text.push_str("th"),
            'Þ' => text.push_str("Th"),
            'ù'..='û' | 'ū' | 'ů' | 'ű' => text.push('u'),
            'Ù'..='Û' | 'Ū' | 'Ů' | 'Ű' => text.push('U'),
            'ü' => text.push_str("ue"),
            'Ü' => text.push_str("Ue"),
            'ý' | 'ÿ' => text.push('y'),
            'Ý' => text.push('Y'),
            'ź' | 'ż' | 'ž' => text.push('z'),
            'Ź' | 'Ż' | 'Ž' => text.push('Z'),
            // Leaving a word out would change what the line says.
            _ if c.is_alphanumeric() => return None,
            _ => text.push(' '),
        }
    }
    // A line that begins with a dash would count as an instruction.
    let text = text.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

impl Natural {
    /// Whether this voice can say the whole line.
    pub fn can_say(&self, line: &str) -> bool {
        plain(line).is_some()
    }

    /// Speaks one line and returns it as 48 kHz mono.
    pub fn speak(&self, line: &str, speed: f32, stop: &AtomicBool) -> Result<Vec<f32>> {
        self.speak_from(&voice_pack::folder()?, line, speed, stop)
    }

    pub fn speak_from(
        &self,
        folder: &Path,
        line: &str,
        speed: f32,
        stop: &AtomicBool,
    ) -> Result<Vec<f32>> {
        let text = plain(line).context("there is nothing to say in that line")?;
        let spoken = Spoken::new(folder);
        let mut command = hidden(folder.join(voice_pack::PROGRAM));
        // Short paths from inside the folder: the program cannot read special
        // letters, which someone's user name may have.
        command
            .current_dir(folder)
            .args(self.settings(speed))
            .arg(format!("--output-filename={}", spoken.name))
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        Job::start("The voice program", &mut command)?.finish(stop)?;
        let bytes = std::fs::read(&spoken.path).context("the voice said nothing")?;
        let (samples, rate) = read_wav(&bytes)?;
        Ok(resample(trim_silence(&samples), rate, SAMPLE_RATE))
    }

    fn settings(&self, speed: f32) -> Vec<String> {
        let (kind, home) = (self.pack.kind(), self.pack.home());
        let mut all = vec![
            format!("--{kind}-model={home}/model.int8.onnx"),
            format!("--{kind}-voices={home}/voices.bin"),
            format!("--{kind}-tokens={home}/tokens.txt"),
            format!("--{kind}-data-dir={home}/espeak-ng-data"),
            format!("--{kind}-length-scale={:.3}", 1.0 / speed.clamp(0.5, 3.0)),
            format!("--sid={}", self.number),
            "--num-threads=2".into(),
        ];
        if self.pack == Pack::Kokoro {
            let accent = if self.british { "gb" } else { "us" };
            all.push(format!("--kokoro-lexicon={home}/lexicon-{accent}-en.txt"));
        }
        all
    }
}

/// The sound file of one line, gone again as soon as it has been read.
struct Spoken {
    name: String,
    path: PathBuf,
}

impl Spoken {
    fn new(folder: &Path) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("line-{}-{number}.wav", std::process::id());
        let path = folder.join(&name);
        Self { name, path }
    }
}

impl Drop for Spoken {
    fn drop(&mut self) {
        // There is none when speaking failed.
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_become_something_the_program_can_read() {
        let same = |line: &str, want: &str| assert_eq!(plain(line).as_deref(), Some(want));
        same("I’m “calm” – always…", "I'm \"calm\" - always...");
        same("Bjørn går på café", "Bjorn gar pa cafe");
        same("  I am here  ", "I am here");
        same("🌊 I float 🌊", "I float");
        for nothing in ["🌊", "...", "", "--", "睡眠"] {
            assert_eq!(plain(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn no_letter_is_ever_left_out() {
        for (line, want) in [
            ("Über alles, Łukasz", "Ueber alles, Lukasz"),
            ("Señor Çelik žije", "Senor Celik zije"),
            ("Jeg er trygg på øya", "Jeg er trygg pa oya"),
        ] {
            assert_eq!(plain(line).as_deref(), Some(want));
        }
        // Windows says the whole line instead.
        assert_eq!(plain("I am спокоен"), None);
        for c in ('\u{80}'..='\u{17f}').filter(|c| c.is_alphabetic()) {
            if let Some(text) = plain(&format!("a{c}a")) {
                assert!(text.len() > 2 && !text.contains(' '), "{c} {text}");
            }
        }
    }

    #[test]
    fn a_line_can_never_be_an_instruction() {
        for line in [
            "--kokoro-model=x",
            "-- help",
            "\u{2014}-help",
            "🌊--sid=3",
            "\"-x",
        ] {
            let text = plain(line).unwrap();
            assert!(
                text.starts_with(|c: char| c.is_ascii_alphanumeric()),
                "{text}"
            );
            assert!(text.is_ascii());
        }
    }

    #[test]
    fn every_voice_has_its_own_id() {
        for (i, voice) in VOICES.iter().enumerate() {
            assert_eq!(find(voice.id), Some(voice));
            assert!(VOICES[..i].iter().all(|other| other.id != voice.id));
        }
        assert!(find("").is_none() && find("kokoro:../../x").is_none());
    }
}

//! The voices that come with Windows. Everything stays on this computer.

use crate::dsp::{SAMPLE_RATE, resample::resample};
use anyhow::{Context, Result};
use std::io::Cursor;
use std::sync::{Mutex, MutexGuard};
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::core::HSTRING;

/// Windows speech crashes the whole app now and then when several threads start
/// it together (about 1 in 10, see `examples/speech_stress.rs`), so every use
/// takes turns.
fn my_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub id: String,
    /// For example "Microsoft Zira (en-US)".
    pub name: String,
}

pub fn voices() -> Result<Vec<Voice>> {
    let _turn = my_turn();
    let all = SpeechSynthesizer::AllVoices()?;
    all.into_iter()
        .map(|v| {
            Ok(Voice {
                id: v.Id()?.to_string_lossy(),
                name: format!("{} ({})", v.DisplayName()?, v.Language()?),
            })
        })
        .collect()
}

pub struct Speaker {
    /// `None` only while being dropped.
    synth: Option<SpeechSynthesizer>,
}

impl Drop for Speaker {
    fn drop(&mut self) {
        let _turn = my_turn();
        self.synth = None;
    }
}

impl Speaker {
    pub fn new() -> Result<Self> {
        let _turn = my_turn();
        let synth = SpeechSynthesizer::new().context("Windows speech is not available")?;
        Ok(Self { synth: Some(synth) })
    }

    /// Speaks one line and returns it as 48 kHz mono.
    pub fn speak(&self, text: &str, voice_id: &str, speed: f32) -> Result<Vec<f32>> {
        let bytes = self.wav(text, voice_id, speed)?;
        let (samples, rate) = read_wav(&bytes)?;
        Ok(resample(trim_silence(&samples), rate, SAMPLE_RATE))
    }

    fn wav(&self, text: &str, voice_id: &str, speed: f32) -> Result<Vec<u8>> {
        let _turn = my_turn();
        let synth = self.synth.as_ref().context("Windows speech has ended")?;
        let all = SpeechSynthesizer::AllVoices()?;
        let chosen = all
            .into_iter()
            .find(|v| v.Id().is_ok_and(|id| id.to_string_lossy() == voice_id));
        // A project from another computer may name a voice this one lacks.
        let voice = match chosen {
            Some(voice) => voice,
            None => SpeechSynthesizer::DefaultVoice()
                .context("No Windows voice is installed. Add one in Settings, Time & language.")?,
        };
        synth.SetVoice(&voice)?;
        synth
            .Options()?
            .SetSpeakingRate(f64::from(speed.clamp(0.5, 3.0)))?;
        let stream = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
            .join()?;
        let size = u32::try_from(stream.Size()?).context("That line is too long")?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0u8; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    }
}

/// Reads a WAV held in memory and mixes it down to one channel.
pub fn read_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32)> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let full = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|s| s as f32 / full))
                .collect::<Result<_, _>>()?
        }
    };
    let channels = usize::from(spec.channels.max(1));
    let mono = samples
        .chunks(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect();
    Ok((mono, spec.sample_rate))
}

/// Windows adds up to a second of silence; the gap setting should decide that.
pub fn trim_silence(samples: &[f32]) -> &[f32] {
    const QUIET: f32 = 0.003;
    const KEEP: usize = 400;
    let Some(first) = samples.iter().position(|s| s.abs() > QUIET) else {
        return &[];
    };
    let last = samples
        .iter()
        .rposition(|s| s.abs() > QUIET)
        .unwrap_or(first);
    &samples[first.saturating_sub(KEEP)..(last + KEEP).min(samples.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_only_the_silent_ends() {
        let mut samples = vec![0.0; 5_000];
        samples.extend([0.5; 100]);
        samples.extend([0.0; 200]);
        samples.extend([0.5; 100]);
        samples.extend([0.0; 9_000]);
        assert_eq!(trim_silence(&samples).len(), 400 + 400 + 399);
        assert!(trim_silence(&[0.0; 50]).is_empty());
        assert!(trim_silence(&[]).is_empty());
    }

    #[test]
    fn windows_speaks_and_speed_changes_the_length() {
        if voices().is_ok_and(|v| v.is_empty()) {
            return;
        }
        let speaker = Speaker::new().unwrap();
        let slow = speaker.speak("I am calm and safe", "", 0.7).unwrap();
        let fast = speaker.speak("I am calm and safe", "", 1.6).unwrap();
        assert!(slow.len() > 48_000 / 2, "{}", slow.len());
        assert!(slow.len() as f32 > fast.len() as f32 * 1.4);
        assert!(slow.iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn markup_is_read_as_plain_text() {
        if voices().is_ok_and(|v| v.is_empty()) {
            return;
        }
        let speaker = Speaker::new().unwrap();
        for text in ["<speak> & \"quotes\"", "Jeg er på vei", "🌊"] {
            speaker.speak(text, "no such voice", 1.0).unwrap();
        }
    }
}

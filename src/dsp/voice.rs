//! The spoken words: clips in order, with gaps, optionally overlapping.

use super::filter::SteepLow;
use super::{SR, Stereo};
use std::f32::consts::TAU;
use std::sync::Arc;

/// Clips are levelled to this loudness while someone is speaking.
pub const VOICE_RMS: f32 = 0.1;
/// Where the silent voice starts. Most adults hear little up here.
pub const SILENT_FROM_HZ: f32 = 17_500.0;

/// One spoken line: 48 kHz mono. 16 bit keeps memory use low.
#[derive(Clone, Debug)]
pub struct Clip {
    samples: Arc<[i16]>,
    gain: f32,
}

impl Clip {
    pub fn new(samples: &[f32]) -> Self {
        let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs())).max(1e-6);
        let gate = peak * 0.05;
        let (sum, count) = samples
            .iter()
            .filter(|s| s.abs() > gate)
            .fold((0.0f64, 0u64), |(sum, n), s| {
                (sum + f64::from(s * s), n + 1)
            });
        let rms = (sum / count.max(1) as f64).sqrt() as f32;
        let scale = 32_000.0 / peak;
        let gain = if rms > 1e-6 {
            VOICE_RMS / rms / scale
        } else {
            0.0
        };
        Self {
            samples: samples.iter().map(|s| (s * scale) as i16).collect(),
            gain,
        }
    }

    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / SR
    }
}

#[derive(Clone, Debug, Default)]
struct Head {
    clip: usize,
    position: usize,
    gap_left: usize,
}

impl Head {
    fn step(&mut self, clips: &[Clip], gap: usize) -> f32 {
        if clips.is_empty() {
            return 0.0;
        }
        if self.gap_left > 0 {
            self.gap_left -= 1;
            return 0.0;
        }
        let clip = &clips[self.clip % clips.len()];
        let sample = clip
            .samples
            .get(self.position)
            .map_or(0.0, |s| f32::from(*s) * clip.gain);
        self.position += 1;
        if self.position >= clip.samples.len() {
            self.position = 0;
            self.clip = (self.clip + 1) % clips.len();
            self.gap_left = gap;
        }
        sample
    }
}

/// Where each overlapping copy sits between the ears.
const PANS: [[f32; 4]; 4] = [
    [0.5, 0.5, 0.5, 0.5],
    [0.3, 0.7, 0.5, 0.5],
    [0.5, 0.2, 0.8, 0.5],
    [0.4, 0.6, 0.15, 0.85],
];

pub struct VoiceTrack {
    clips: Arc<[Clip]>,
    heads: [Head; 4],
    silent: SilentShift,
}

impl VoiceTrack {
    pub fn new(clips: Arc<[Clip]>) -> Self {
        let heads = Self::start(&clips);
        Self {
            clips,
            heads,
            silent: SilentShift::new(),
        }
    }

    fn start(clips: &[Clip]) -> [Head; 4] {
        // Copies begin on different lines, slightly apart, so they never chorus.
        std::array::from_fn(|i| Head {
            clip: i * clips.len().div_ceil(4),
            position: 0,
            gap_left: i * (SR * 0.77) as usize,
        })
    }

    /// Back to the first line.
    pub fn restart(&mut self) {
        self.heads = Self::start(&self.clips);
    }

    pub fn set_clips(&mut self, clips: &Arc<[Clip]>) {
        if !Arc::ptr_eq(&self.clips, clips) {
            self.heads = Self::start(clips);
            self.clips = clips.clone();
        }
    }

    /// The voice at its natural loudness.
    pub fn step(&mut self, layers: u8, gap_seconds: f32, silent: bool) -> Stereo {
        let count = usize::from(layers.clamp(1, 4));
        let gap = (gap_seconds * SR) as usize;
        let share = 1.0 / (count as f32).sqrt();
        let mut out = [0.0; 2];
        for (head, pan) in self.heads.iter_mut().zip(PANS[count - 1]).take(count) {
            let s = head.step(&self.clips, gap) * share;
            out[0] += s * ((1.0 - pan) * 2.0).min(1.0);
            out[1] += s * (pan * 2.0).min(1.0);
        }
        if silent {
            return [self.silent.step((out[0] + out[1]) * 0.5); 2];
        }
        out
    }
}

/// Half the width of the speech band that gets moved, in Hz.
const HALF_BAND: f32 = 1_150.0;
/// Middle of the speech band that carries the words.
const SPEECH_CENTRE: f32 = 1_350.0;

/// Moves speech up to 17.5 kHz and above (single sideband, Weaver's method), so
/// nothing spills down into the easily heard range.
struct SilentShift {
    low: [SteepLow; 2],
    fold: f32,
    lift: f32,
}

impl SilentShift {
    fn new() -> Self {
        let low = SteepLow::new(HALF_BAND * 0.85);
        Self {
            low: [low.clone(), low],
            fold: 0.0,
            lift: 0.0,
        }
    }

    fn step(&mut self, x: f32) -> f32 {
        self.fold = (self.fold + SPEECH_CENTRE / SR).fract();
        self.lift = (self.lift + (SILENT_FROM_HZ + HALF_BAND) / SR).fract();
        let (fold_sin, fold_cos) = (self.fold * TAU).sin_cos();
        let (lift_sin, lift_cos) = (self.lift * TAU).sin_cos();
        let i = self.low[0].step(x * fold_cos);
        let q = self.low[1].step(x * fold_sin);
        2.0 * (i * lift_cos + q * lift_sin)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn tone(hz: f32, level: f32, seconds: f32) -> Clip {
        let samples: Vec<f32> = (0..(SR * seconds) as usize)
            .map(|i| (TAU * hz * i as f32 / SR).sin() * level)
            .collect();
        Clip::new(&samples)
    }

    #[test]
    fn quiet_and_loud_recordings_end_up_equal() {
        for level in [0.01, 0.9] {
            let mut track = VoiceTrack::new([tone(300.0, level, 1.0)].into());
            let out: Vec<f32> = (0..40_000).map(|_| track.step(1, 1.0, false)[0]).collect();
            assert!((rms(&out) / VOICE_RMS - 1.0).abs() < 0.08);
        }
    }

    #[test]
    fn lines_play_in_order_with_the_gap_between() {
        let clips = [tone(300.0, 0.5, 0.5), tone(900.0, 0.5, 0.5)];
        let mut track = VoiceTrack::new(clips.into());
        let out: Vec<f32> = (0..72_000).map(|_| track.step(1, 0.5, false)[0]).collect();
        assert!(level_at(&out[..24_000], 300.0) > 0.1);
        assert!(rms(&out[24_100..47_900]) < 1e-6);
        assert!(level_at(&out[48_200..71_900], 900.0) > 0.1);
    }

    #[test]
    fn no_clips_or_silent_clips_do_not_hang_or_crash() {
        let mut none = VoiceTrack::new(Arc::from(Vec::new()));
        assert_eq!(none.step(4, 0.0, true), [0.0, 0.0]);
        let mut empty = VoiceTrack::new([Clip::new(&[]), Clip::new(&[0.0; 10])].into());
        (0..100).for_each(|_| assert_eq!(empty.step(3, 0.0, false), [0.0, 0.0]));
    }

    #[test]
    fn silent_mode_leaves_nothing_in_the_easily_heard_range() {
        let mut track = VoiceTrack::new([tone(1_000.0, 0.5, 2.0)].into());
        let out: Vec<f32> = (0..90_000).map(|_| track.step(1, 0.0, true)[0]).collect();
        let settled = &out[20_000..];
        let mut low = SteepLow::new(12_000.0);
        let heard: Vec<f32> = settled.iter().map(|s| low.step(*s)).collect();
        assert!(rms(settled) > 0.05, "voice missing: {}", rms(settled));
        assert!(rms(&heard[2_000..]) < rms(settled) * 0.05, "voice leaks");
        // 1000 Hz lands 350 Hz under the lifted centre of 18 650 Hz.
        assert!(level_at(settled, 18_300.0) > 0.1);
    }
}

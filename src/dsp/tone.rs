//! The frequency layers.

use super::{Glide, SR, Stereo, slider_gain};
use crate::model::{ToneLayer, ToneMode, Waveform};
use std::f64::consts::TAU;

/// (frequency ratio, level) for each partial.
type Partials = &'static [(f64, f32)];

const SINE: Partials = &[(1.0, 1.0)];
const WARM: Partials = &[
    (1.0, 1.0),
    (0.5, 0.22),
    (2.0, 0.16),
    (3.0, 0.06),
    (1.0015, 0.25),
];
const BOWL: Partials = &[
    (1.0, 1.0),
    (1.0022, 0.45),
    (2.71, 0.22),
    (2.716, 0.1),
    (5.15, 0.07),
];

const MAX_PARTIALS: usize = 5;

fn partials(waveform: Waveform) -> Partials {
    match waveform {
        Waveform::Sine => SINE,
        Waveform::Warm => WARM,
        Waveform::Bowl => BOWL,
    }
}

#[derive(Clone, Debug)]
pub struct Tone {
    /// Turns, one per ear and partial. f64 so pitch stays exact for hours.
    phase: [[f64; MAX_PARTIALS]; 2],
    beat_phase: f64,
    swell_phase: f64,
    volume: Glide,
    pulse: Glide,
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            phase: [[0.0; MAX_PARTIALS]; 2],
            beat_phase: 0.0,
            swell_phase: 0.0,
            volume: Glide::new(0.0, 0.05),
            pulse: Glide::new(1.0, 0.002),
        }
    }
}

impl Tone {
    pub fn step(&mut self, layer: &ToneLayer) -> Stereo {
        let sr = f64::from(SR);
        let beat = f64::from(layer.beat_hz);
        let base = f64::from(layer.hz);
        // The beat is split around the chosen pitch, so the middle stays exact.
        let pitch = match layer.mode {
            ToneMode::Binaural => [base - beat / 2.0, base + beat / 2.0],
            ToneMode::Steady | ToneMode::Pulse => [base, base],
        };
        self.beat_phase = (self.beat_phase + beat / sr).fract();
        self.swell_phase = (self.swell_phase + 0.07 / sr).fract();
        let pulse = match layer.mode {
            ToneMode::Pulse => (0.5 - 0.5 * (self.beat_phase * TAU).cos()) as f32,
            ToneMode::Steady | ToneMode::Binaural => 1.0,
        };
        let swell = match layer.waveform {
            Waveform::Bowl => 0.75 + 0.25 * (self.swell_phase * TAU).sin() as f32,
            Waveform::Sine | Waveform::Warm => 1.0,
        };
        let set = partials(layer.waveform);
        let evenness = 1.0 / set.iter().map(|(_, l)| l * l).sum::<f32>().sqrt();
        let gain = 0.3
            * evenness
            * swell
            * self.pulse.step(pulse)
            * self.volume.step(slider_gain(layer.volume));
        std::array::from_fn(|ear| {
            let sum: f32 = set
                .iter()
                .zip(self.phase[ear].iter_mut())
                .map(|((ratio, level), phase)| {
                    *phase = (*phase + pitch[ear] * ratio / sr).fract();
                    (*phase * TAU).sin() as f32 * level
                })
                .sum();
            sum * gain
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn play(layer: &ToneLayer, seconds: f32) -> Vec<Stereo> {
        let mut tone = Tone::default();
        (0..(seconds * SR) as usize)
            .map(|_| tone.step(layer))
            .collect()
    }

    #[test]
    fn pitch_is_exact_for_every_waveform() {
        for waveform in [Waveform::Sine, Waveform::Warm, Waveform::Bowl] {
            let layer = ToneLayer {
                hz: 432.0,
                waveform,
                volume: 1.0,
                ..Default::default()
            };
            let out = channel(&play(&layer, 2.0), 0);
            let on = level_at(&out, 432.0);
            assert!(on > 0.15, "{waveform:?} {on}");
            assert!(on > 20.0 * level_at(&out, 440.0), "{waveform:?}");
        }
    }

    #[test]
    fn binaural_gives_each_ear_its_own_pitch() {
        let layer = ToneLayer {
            hz: 200.0,
            beat_hz: 10.0,
            mode: ToneMode::Binaural,
            waveform: Waveform::Sine,
            volume: 1.0,
        };
        let out = play(&layer, 2.0);
        let (l, r) = (channel(&out, 0), channel(&out, 1));
        assert!(level_at(&l, 195.0) > 50.0 * level_at(&l, 205.0));
        assert!(level_at(&r, 205.0) > 50.0 * level_at(&r, 195.0));
    }

    #[test]
    fn pulse_goes_quiet_at_the_beat_rate() {
        let layer = ToneLayer {
            hz: 400.0,
            beat_hz: 4.0,
            mode: ToneMode::Pulse,
            waveform: Waveform::Sine,
            volume: 1.0,
        };
        let out = channel(&play(&layer, 2.0), 0);
        // Second 1.0 is a trough, 1.125 a peak.
        let around = |centre: usize| rms(&out[centre - 480..centre + 480]);
        let (trough, peak) = (around(48_000), around(54_000));
        assert!(peak > 10.0 * trough, "peak {peak} trough {trough}");
    }

    #[test]
    fn starting_and_changing_volume_never_clicks() {
        let mut layer = ToneLayer {
            hz: 100.0,
            waveform: Waveform::Sine,
            volume: 1.0,
            ..Default::default()
        };
        let mut tone = Tone::default();
        let mut last = 0.0f32;
        for i in 0..SR as usize {
            if i == 24_000 {
                layer.volume = 0.0;
            }
            let s = tone.step(&layer)[0];
            assert!((s - last).abs() < 0.01);
            last = s;
        }
    }
}

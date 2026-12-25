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

/// Sound from the side reaches one ear about 0.65 ms before the other: each ear
/// is half of that away from the middle.
const EAR_DELAY: f64 = 0.000_325;
/// Beyond this part of a turn, high pitches would seem to jump sides.
const MAX_EAR_TURN: f64 = 0.2;
/// A little softer than one tone, because the peaks of three add up.
const LAYERED_LEVEL: f64 = 0.43;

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
    /// How far the tone circles, from 0 to 1.
    circling: Glide,
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            phase: [[0.0; MAX_PARTIALS]; 2],
            beat_phase: 0.0,
            swell_phase: 0.0,
            volume: Glide::new(0.0, 0.05),
            pulse: Glide::new(1.0, 0.002),
            circling: Glide::new(0.0, 0.05),
        }
    }
}

impl Tone {
    pub fn step(&mut self, layer: &ToneLayer) -> Stereo {
        let sr = f64::from(SR);
        let beat = f64::from(layer.beat_hz);
        let base = f64::from(layer.hz);
        // The left ear keeps the chosen pitch and only the right one moves up.
        // Layered adds a pitch on each side, so there both ears have it.
        let pitch = match layer.mode {
            ToneMode::Binaural | ToneMode::Layered => [base, base + beat],
            ToneMode::Steady | ToneMode::Pulse | ToneMode::Circling => [base, base],
        };
        self.beat_phase = (self.beat_phase + beat / sr).fract();
        self.swell_phase = (self.swell_phase + 0.07 / sr).fract();
        let pulse = match layer.mode {
            ToneMode::Pulse => (0.5 - 0.5 * (self.beat_phase * TAU).cos()) as f32,
            // Three equal tones, one beat apart, are the middle one times this.
            ToneMode::Layered => {
                ((1.0 + 2.0 * (self.beat_phase * TAU).cos()) * LAYERED_LEVEL) as f32
            }
            ToneMode::Steady | ToneMode::Binaural | ToneMode::Circling => 1.0,
        };
        let circling = f64::from(self.circling.step(match layer.mode {
            ToneMode::Circling => 1.0,
            _ => 0.0,
        }));
        let side = circling * (self.beat_phase * TAU).sin();
        let shift = (base * EAR_DELAY).min(MAX_EAR_TURN) * side;
        let shift = [shift, -shift];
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
                    ((*phase + shift[ear] * ratio) * TAU).sin() as f32 * level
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
    fn binaural_keeps_the_chosen_pitch_in_the_left_ear() {
        let layer = ToneLayer {
            hz: 200.0,
            beat_hz: 10.0,
            mode: ToneMode::Binaural,
            waveform: Waveform::Sine,
            volume: 1.0,
        };
        let out = play(&layer, 2.0);
        let (l, r) = (channel(&out, 0), channel(&out, 1));
        assert!(level_at(&l, 200.0) > 50.0 * level_at(&l, 210.0));
        assert!(level_at(&r, 210.0) > 50.0 * level_at(&r, 200.0));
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
    fn layered_gives_each_ear_three_pitches_with_the_chosen_one_in_both() {
        let layer = ToneLayer {
            hz: 204.0,
            beat_hz: 4.0,
            mode: ToneMode::Layered,
            waveform: Waveform::Sine,
            volume: 1.0,
        };
        let out = play(&layer, 4.0);
        let single = ToneLayer {
            mode: ToneMode::Binaural,
            ..layer
        };
        let single = rms(&channel(&play(&single, 4.0), 0));
        for (ear, pitches, absent) in [
            (0, [200.0, 204.0, 208.0], 212.0),
            (1, [204.0, 208.0, 212.0], 200.0),
        ] {
            let sound = channel(&out, ear);
            let levels = pitches.map(|hz| level_at(&sound, hz));
            for level in levels {
                assert!((level / levels[1] - 1.0).abs() < 0.1, "{levels:?}");
                assert!(level > 20.0 * level_at(&sound, absent));
            }
            let loudness = rms(&sound) / single;
            assert!((0.7..0.8).contains(&loudness), "{loudness}");
        }
    }

    #[test]
    fn circling_reaches_each_ear_first_in_turn() {
        let layer = ToneLayer {
            hz: 300.0,
            beat_hz: 1.0,
            mode: ToneMode::Circling,
            waveform: Waveform::Sine,
            volume: 1.0,
        };
        let out = play(&layer, 3.0);
        // How many samples the right ear is behind the left one.
        let behind = |second: f32| {
            let at = (second * SR) as usize;
            let alike = |lag: i32| -> f32 {
                (at..at + 1_600)
                    .map(|i| out[i][0] * out[(i as i32 + lag) as usize][1])
                    .sum()
            };
            (-60..=60)
                .max_by(|a, b| alike(*a).total_cmp(&alike(*b)))
                .unwrap()
        };
        assert!((25..=35).contains(&behind(1.235)), "{}", behind(1.235));
        assert!((-35..=-25).contains(&behind(1.735)), "{}", behind(1.735));
        assert!(behind(1.985).abs() <= 6, "{}", behind(1.985));
        let (l, r) = (rms(&channel(&out, 0)), rms(&channel(&out, 1)));
        assert!((l / r - 1.0).abs() < 0.02, "both ears are equally loud");
    }

    #[test]
    fn switching_between_kinds_of_beat_never_clicks() {
        let mut layer = ToneLayer {
            hz: 100.0,
            beat_hz: 2.0,
            waveform: Waveform::Sine,
            volume: 1.0,
            ..Default::default()
        };
        let modes = [
            ToneMode::Circling,
            ToneMode::Layered,
            ToneMode::Binaural,
            ToneMode::Circling,
            ToneMode::Pulse,
        ];
        let mut tone = Tone::default();
        let mut last = [0.0f32; 2];
        for i in 0..5 * 7_000 {
            layer.mode = modes[i / 7_000];
            let s = tone.step(&layer);
            for ear in 0..2 {
                assert!((s[ear] - last[ear]).abs() < 0.03, "{:?}", layer.mode);
            }
            last = s;
        }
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

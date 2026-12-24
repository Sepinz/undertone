//! Small filters shared by the noise generators and the silent voice.

use super::{Rng, SR};
use std::f32::consts::{PI, TAU};

/// One-pole low-pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    state: f32,
}

impl OnePole {
    pub fn low(&mut self, x: f32, cutoff: f32) -> f32 {
        let rate = 1.0 - (-TAU * cutoff / SR).exp();
        self.state += (x - self.state) * rate;
        self.state
    }

    pub fn high(&mut self, x: f32, cutoff: f32) -> f32 {
        x - self.low(x, cutoff)
    }
}

/// State-variable band-pass whose centre can move every sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct BandPass {
    band: f32,
    low: f32,
}

impl BandPass {
    pub fn step(&mut self, x: f32, centre: f32, q: f32) -> f32 {
        let g = (PI * centre.min(SR * 0.45) / SR).tan();
        let k = 1.0 / q;
        let band = (self.band + g * (x - self.low)) / (1.0 + g * (g + k));
        let low = self.low + g * band;
        self.band = 2.0 * band - self.band;
        self.low = 2.0 * low - self.low;
        band * k
    }
}

/// 8th-order Butterworth low-pass (four biquads).
#[derive(Clone, Debug)]
pub struct SteepLow {
    coeffs: [[f32; 5]; 4],
    state: [[f32; 2]; 4],
}

impl SteepLow {
    pub fn new(cutoff: f32) -> Self {
        let w = TAU * cutoff / SR;
        let coeffs = std::array::from_fn(|i| {
            let q = 1.0 / (2.0 * (PI * (2 * i + 1) as f32 / 16.0).cos());
            let alpha = w.sin() / (2.0 * q);
            let norm = 1.0 + alpha;
            let b1 = (1.0 - w.cos()) / norm;
            [
                b1 / 2.0,
                b1,
                b1 / 2.0,
                -2.0 * w.cos() / norm,
                (1.0 - alpha) / norm,
            ]
        });
        Self {
            coeffs,
            state: [[0.0; 2]; 4],
        }
    }

    pub fn step(&mut self, x: f32) -> f32 {
        self.coeffs
            .iter()
            .zip(self.state.iter_mut())
            .fold(x, |x, (c, s)| {
                let y = c[0] * x + s[0];
                s[0] = c[1] * x - c[3] * y + s[1];
                s[1] = c[2] * x - c[4] * y;
                y
            })
    }
}

/// Pink noise (Paul Kellet's filter).
#[derive(Clone, Copy, Debug, Default)]
pub struct Pink {
    b: [f32; 7],
}

impl Pink {
    pub fn step(&mut self, rng: &mut Rng) -> f32 {
        let w = rng.signed();
        let b = &mut self.b;
        b[0] = 0.99886 * b[0] + w * 0.0555179;
        b[1] = 0.99332 * b[1] + w * 0.0750759;
        b[2] = 0.96900 * b[2] + w * 0.153_852;
        b[3] = 0.86650 * b[3] + w * 0.3104856;
        b[4] = 0.55000 * b[4] + w * 0.5329522;
        b[5] = -0.7616 * b[5] - w * 0.0168980;
        let out = b.iter().sum::<f32>() + w * 0.5362;
        b[6] = w * 0.115926;
        out * 0.18
    }
}

/// Brown noise: a leaky running sum of white noise.
#[derive(Clone, Copy, Debug, Default)]
pub struct Brown {
    sum: f32,
}

impl Brown {
    pub fn step(&mut self, rng: &mut Rng) -> f32 {
        self.sum = self.sum * 0.996 + rng.signed() * 0.05;
        self.sum
    }
}

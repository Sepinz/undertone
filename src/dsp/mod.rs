//! Sound generation. Everything here is deterministic for a given seed, and the
//! same code runs for the live preview and for exports.

pub mod ambience;
pub mod filter;
pub mod mixer;
pub mod pcm;
pub mod resample;
pub mod tone;
pub mod voice;

pub const SAMPLE_RATE: u32 = 48_000;
pub const SR: f32 = SAMPLE_RATE as f32;
/// Every built-in sound and every imported file is levelled to this loudness.
pub const NOMINAL_RMS: f32 = 0.12;

pub type Stereo = [f32; 2];

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Slider position to gain. Squared, so the slider feels even to the ear.
pub fn slider_gain(volume: f32) -> f32 {
    volume * volume
}

/// Small, fast random numbers (xorshift). Quality is plenty for noise.
#[derive(Clone, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self((seed.wrapping_mul(0x9E37_79B9) ^ 0x5DEE_CE6D) | 1)
    }

    pub fn next_u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// 0..1
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    /// -1..1
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
}

/// A value that glides to its target, so moving a slider never clicks.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    value: f32,
    rate: f32,
}

impl Glide {
    pub fn new(value: f32, seconds: f32) -> Self {
        Self {
            value,
            rate: 1.0 - (-1.0 / (seconds * SR)).exp(),
        }
    }

    pub fn step(&mut self, target: f32) -> f32 {
        self.value += (target - self.value) * self.rate;
        self.value
    }

    pub fn value(&self) -> f32 {
        self.value
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::{SR, Stereo};

    /// How much of one frequency is in a signal (Goertzel), as an amplitude.
    pub fn level_at(signal: &[f32], hz: f32) -> f32 {
        let w = std::f64::consts::TAU * f64::from(hz) / f64::from(SR);
        let coeff = 2.0 * w.cos();
        let n = signal.len() as f64;
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for (i, x) in signal.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
            let s = f64::from(*x) * window + coeff * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        ((s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt() * 4.0 / n) as f32
    }

    pub fn rms(signal: &[f32]) -> f32 {
        (signal.iter().map(|x| x * x).sum::<f32>() / signal.len().max(1) as f32).sqrt()
    }

    pub fn channel(frames: &[Stereo], ch: usize) -> Vec<f32> {
        frames.iter().map(|f| f[ch]).collect()
    }
}

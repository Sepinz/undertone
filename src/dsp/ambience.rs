//! Built-in background sounds, made from filtered noise and tiny resonances.

use super::filter::{BandPass, Brown, OnePole, Pink};
use super::{NOMINAL_RMS, Rng, SR, Stereo};
use crate::model::AmbienceKind;
use std::f32::consts::TAU;

const PINGS: usize = 40;

/// One drop, bubble or spark: a short decaying sine, optionally bending.
#[derive(Clone, Copy, Debug, Default)]
struct Ping {
    phase: f32,
    hz: f32,
    bend: f32,
    level: f32,
    decay: f32,
    attack: f32,
    pan: f32,
}

#[derive(Clone, Debug)]
struct Pings {
    pool: [Ping; PINGS],
    next: usize,
}

impl Pings {
    fn new() -> Self {
        Self {
            pool: [Ping::default(); PINGS],
            next: 0,
        }
    }

    fn add(&mut self, ping: Ping) {
        self.pool[self.next] = ping;
        self.next = (self.next + 1) % PINGS;
    }

    fn step(&mut self) -> Stereo {
        let mut out = [0.0; 2];
        for p in self.pool.iter_mut().filter(|p| p.level > 1e-5) {
            p.phase = (p.phase + p.hz / SR).fract();
            p.hz *= p.bend;
            p.level *= p.decay;
            p.attack = (p.attack + 0.02).min(1.0);
            let s = (p.phase * TAU).sin() * p.level * p.attack;
            out[0] += s * (1.0 - p.pan);
            out[1] += s * p.pan;
        }
        out
    }
}

fn decay_for(seconds: f32) -> f32 {
    (-1.0 / (seconds * SR)).exp()
}

/// One crackle: a tiny burst of noise.
#[derive(Clone, Copy, Debug, Default)]
struct Spark {
    level: f32,
    decay: f32,
    pan: f32,
}

/// Slow random wandering between 0 and 1.
#[derive(Clone, Debug)]
struct Wander {
    from: f32,
    to: f32,
    progress: f32,
    step: f32,
    seconds: (f32, f32),
}

impl Wander {
    fn new(rng: &mut Rng, low: f32, high: f32) -> Self {
        Self {
            from: rng.unit(),
            to: rng.unit(),
            progress: 0.0,
            step: 1.0 / (rng.between(low, high) * SR),
            seconds: (low, high),
        }
    }

    fn step(&mut self, rng: &mut Rng) -> f32 {
        self.progress += self.step;
        if self.progress >= 1.0 {
            self.progress = 0.0;
            self.from = self.to;
            self.to = rng.unit();
            self.step = 1.0 / (rng.between(self.seconds.0, self.seconds.1) * SR);
        }
        let s = self.progress * self.progress * (3.0 - 2.0 * self.progress);
        self.from + (self.to - self.from) * s
    }
}

/// One rolling wave. Several run out of step with each other.
#[derive(Clone, Debug)]
struct Wave {
    progress: f32,
    step: f32,
    size: f32,
    pan: f32,
}

impl Wave {
    fn new(rng: &mut Rng, progress: f32) -> Self {
        Self {
            progress,
            step: 1.0 / (rng.between(8.0, 14.0) * SR),
            size: rng.between(0.55, 1.0),
            pan: rng.between(0.3, 0.7),
        }
    }

    /// Swells up, breaks at 40 percent, then washes out.
    fn step(&mut self, rng: &mut Rng) -> f32 {
        self.progress += self.step;
        if self.progress >= 1.0 {
            *self = Self::new(rng, 0.0);
        }
        let shape = if self.progress < 0.4 {
            (self.progress / 0.4).powi(2)
        } else {
            (1.0 - (self.progress - 0.4) / 0.6).powi(3)
        };
        shape * self.size
    }
}

const ECHOES: usize = 512;

/// One noise for both ears, each with its own short echo. The echoes and the
/// loudness go round a quarter and half a turn apart, so the noise circles.
#[derive(Clone, Debug)]
struct Circle {
    past: [f32; ECHOES],
    at: usize,
    turn: f32,
}

impl Circle {
    const SECONDS: f32 = 8.0;
    /// The echo comes between 0.5 and 7.5 ms later.
    const ECHO: (f32, f32) = (0.004 * SR, 0.0035 * SR);
    const LEAN: f32 = 0.35;

    fn new() -> Self {
        Self {
            past: [0.0; ECHOES],
            at: 0,
            turn: 0.0,
        }
    }

    fn echo(&self, samples: f32) -> f32 {
        let whole = samples as usize;
        let part = samples - whole as f32;
        let back = |n: usize| self.past[(self.at + ECHOES - n) % ECHOES];
        back(whole) * (1.0 - part) + back(whole + 1) * part
    }

    fn step(&mut self, noise: f32) -> Stereo {
        self.at = (self.at + 1) % ECHOES;
        self.past[self.at] = noise;
        self.turn = (self.turn + 1.0 / (Self::SECONDS * SR)).fract();
        let (sin, cos) = (self.turn * TAU).sin_cos();
        let (middle, sway) = Self::ECHO;
        [(cos, sin), (sin, -sin)].map(|(echo, lean)| {
            let sound = noise + 0.8 * self.echo(middle + sway * echo);
            sound * (1.0 + Self::LEAN * lean)
        })
    }
}

#[derive(Clone, Debug)]
pub struct Ambience {
    kind: AmbienceKind,
    rng: Rng,
    pink: [Pink; 2],
    brown: [Brown; 2],
    poles: [[OnePole; 2]; 2],
    bands: [[BandPass; 2]; 2],
    pings: Pings,
    sparks: [Spark; 6],
    wander: [Wander; 3],
    waves: [Wave; 3],
    circle: Circle,
}

impl Ambience {
    pub fn new(kind: AmbienceKind, seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let wander = [
            Wander::new(&mut rng, 2.0, 6.0),
            Wander::new(&mut rng, 1.0, 4.0),
            Wander::new(&mut rng, 5.0, 12.0),
        ];
        let waves = [
            Wave::new(&mut rng, 0.15),
            Wave::new(&mut rng, 0.5),
            Wave::new(&mut rng, 0.85),
        ];
        Self {
            kind,
            rng,
            pink: Default::default(),
            brown: Default::default(),
            poles: Default::default(),
            bands: Default::default(),
            pings: Pings::new(),
            sparks: Default::default(),
            wander,
            waves,
            circle: Circle::new(),
        }
    }

    pub fn kind(&self) -> &AmbienceKind {
        &self.kind
    }

    /// The number beside each sound brings it to the shared loudness.
    pub fn step(&mut self) -> Stereo {
        let (raw, level) = match self.kind {
            AmbienceKind::Rain => (self.rain(), 1.71),
            AmbienceKind::Ocean => (self.ocean(), 1.85),
            AmbienceKind::Wind => (self.wind(), 3.97),
            AmbienceKind::Stream => (self.stream(), 1.92),
            AmbienceKind::Fire => (self.fire(), 2.73),
            AmbienceKind::White => (self.each(|s, _| s.rng.signed()), 1.73),
            AmbienceKind::Pink => (self.each(|s, ch| s.pink_noise(ch)), 1.0),
            AmbienceKind::Brown => (self.each(|s, ch| s.brown_noise(ch)), 3.07),
            AmbienceKind::Moving => (self.moving(), 0.7),
            // Files are streamed by `pcm`, not generated.
            AmbienceKind::File(_) => ([0.0; 2], 0.0),
        };
        raw.map(|s| s * level * NOMINAL_RMS)
    }

    fn pink_noise(&mut self, ch: usize) -> f32 {
        self.pink[ch].step(&mut self.rng) * 3.0
    }

    fn brown_noise(&mut self, ch: usize) -> f32 {
        self.brown[ch].step(&mut self.rng)
    }

    fn moving(&mut self) -> Stereo {
        let noise = self.pink_noise(0);
        self.circle.step(noise)
    }

    fn each(&mut self, mut make: impl FnMut(&mut Self, usize) -> f32) -> Stereo {
        [make(self, 0), make(self, 1)]
    }

    /// True on average `per_second` times each second.
    fn chance(&mut self, per_second: f32) -> bool {
        self.rng.unit() < per_second / SR
    }

    fn rain(&mut self) -> Stereo {
        let sway = 0.85 + 0.3 * self.wander[2].step(&mut self.rng);
        if self.chance(140.0) {
            let size = self.rng.unit().powi(4);
            let ping = Ping {
                hz: self.rng.between(1_400.0, 6_500.0) * (1.0 - 0.6 * size),
                bend: 1.0,
                level: 0.12 + 1.6 * size,
                decay: decay_for(self.rng.between(0.001, 0.005)),
                pan: self.rng.between(0.08, 0.92),
                ..Default::default()
            };
            self.pings.add(ping);
        }
        let drops = self.pings.step();
        self.each(|s, ch| {
            let hiss = s.pink_noise(ch) + s.rng.signed() * 0.35;
            let body = s.poles[ch][0].high(hiss, 320.0);
            let soft = s.poles[ch][1].low(body, 7_500.0);
            soft * sway + s.brown_noise(ch) * 0.6 + drops[ch]
        })
    }

    fn ocean(&mut self) -> Stereo {
        let mut swell = [0.0f32; 2];
        for i in 0..self.waves.len() {
            let level = self.waves[i].step(&mut self.rng);
            let pan = self.waves[i].pan;
            swell[0] += level * (1.0 - pan) * 1.6;
            swell[1] += level * pan * 1.6;
        }
        self.each(|s, ch| {
            let size = swell[ch];
            let noise = s.pink_noise(ch);
            let deep = s.brown_noise(ch) * 1.6;
            // Bigger waves are brighter: the foam opens the filter.
            let wash = s.poles[ch][0].low(noise, 300.0 + 5_200.0 * (size * size).min(1.5));
            let spray = s.rng.signed();
            let foam = s.poles[ch][1].high(spray, 3_000.0) * size * size * 0.12;
            deep * (0.18 + 0.35 * size) + wash * (0.1 + 0.8 * size) + foam
        })
    }

    fn wind(&mut self) -> Stereo {
        let gust = self.wander[0].step(&mut self.rng);
        let turn = self.wander[1].step(&mut self.rng);
        let lean = self.wander[2].step(&mut self.rng);
        self.each(|s, ch| {
            let noise = s.pink_noise(ch);
            let side = if ch == 0 { lean } else { 1.0 - lean };
            let low = s.bands[ch][0].step(noise, 180.0 + 260.0 * gust + 60.0 * side, 1.1);
            let howl = s.bands[ch][1].step(noise, 480.0 + 520.0 * gust * turn, 4.5);
            let air = s.poles[ch][0].high(noise, 2_500.0) * 0.08;
            (low * 1.1 + howl * 0.7 * gust + air) * (0.35 + 0.65 * gust) * (0.8 + 0.4 * side)
        })
    }

    fn stream(&mut self) -> Stereo {
        let flow = self.wander[1].step(&mut self.rng);
        if self.chance(55.0 + 50.0 * flow) {
            // Small bubbles ring higher and die sooner.
            let size = self.rng.unit();
            let ping = Ping {
                hz: 420.0 + 1_900.0 * size * size,
                bend: 1.0 + self.rng.between(0.8, 8.8) / SR,
                level: self.rng.unit().powi(2) * 0.9,
                decay: decay_for(0.034 - 0.022 * size),
                pan: self.rng.between(0.1, 0.9),
                ..Default::default()
            };
            self.pings.add(ping);
        }
        let bubbles = self.pings.step();
        self.each(|s, ch| {
            let noise = s.pink_noise(ch);
            let body = s.bands[ch][0].step(noise, 520.0 + 240.0 * flow, 0.7);
            let sparkle = s.bands[ch][1].step(noise, 2_600.0, 0.8);
            body * 0.95 + sparkle * 0.75 + bubbles[ch]
        })
    }

    fn fire(&mut self) -> Stereo {
        let glow = self.wander[0].step(&mut self.rng);
        let busy = self.wander[1].step(&mut self.rng);
        // Sparks come in clusters, with a loud pop now and then.
        if self.chance(4.0 + 70.0 * busy.powi(3)) {
            let size = self.rng.unit().powi(5);
            let slot = self.rng.next_u32() as usize % self.sparks.len();
            self.sparks[slot] = Spark {
                level: 0.25 + 5.5 * size,
                decay: decay_for(self.rng.between(0.0003, 0.0012) + 0.004 * size),
                pan: self.rng.between(0.2, 0.8),
            };
        }
        let mut snap = [0.0f32; 2];
        for spark in &mut self.sparks {
            spark.level *= spark.decay;
            let burst = self.rng.signed() * spark.level;
            snap[0] += burst * (1.0 - spark.pan);
            snap[1] += burst * spark.pan;
        }
        self.each(|s, ch| {
            let rumble = s.brown_noise(ch) * (0.8 + 0.5 * glow);
            let noise = s.pink_noise(ch);
            let breath = s.bands[ch][0].step(noise, 240.0 + 120.0 * glow, 0.6);
            let hiss = s.poles[ch][1].high(noise, 5_000.0) * 0.05;
            let crack = s.poles[ch][0].high(snap[ch], 900.0);
            rumble + breath * 0.22 + hiss + crack
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn play(kind: AmbienceKind, seconds: usize) -> Vec<Stereo> {
        let mut sound = Ambience::new(kind, 7);
        (0..seconds * SR as usize).map(|_| sound.step()).collect()
    }

    #[test]
    fn every_sound_is_equally_loud_and_never_broken() {
        let mut wrong = Vec::new();
        for kind in AmbienceKind::BUILT_IN {
            let left = channel(&play(kind.clone(), 40), 0);
            assert!(left.iter().all(|s| s.is_finite()), "{kind:?}");
            let dc = left.iter().sum::<f32>() / left.len() as f32;
            assert!(dc.abs() < 0.02, "{kind:?} dc {dc}");
            let ratio = rms(&left) / NOMINAL_RMS;
            if !(0.8..1.25).contains(&ratio) {
                wrong.push(format!("{kind:?} is {ratio:.3} times too loud"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn ears_hear_different_noise() {
        for kind in AmbienceKind::BUILT_IN {
            let out = play(kind.clone(), 4);
            let (l, r) = (channel(&out, 0), channel(&out, 1));
            let dot = l.iter().zip(&r).map(|(l, r)| l * r).sum::<f32>() / l.len() as f32;
            // The moving one is a single noise that both ears follow.
            let limit = if kind == AmbienceKind::Moving {
                0.85
            } else {
                0.6
            };
            let same = dot / (rms(&l) * rms(&r));
            assert!(same < limit, "{kind:?} is nearly mono: {same}");
        }
    }

    #[test]
    fn moving_noise_goes_from_ear_to_ear() {
        let out = play(AmbienceKind::Moving, 16);
        // How much louder the left ear is, in the second around this one.
        let left = |second: f32| {
            let from = ((second - 0.5) * SR) as usize;
            let part = &out[from..from + SR as usize];
            rms(&channel(part, 0)) / rms(&channel(part, 1))
        };
        for round in [0.0, 8.0] {
            assert!(left(round + 2.0) > 1.4, "{}", left(round + 2.0));
            assert!(left(round + 6.0) < 0.7, "{}", left(round + 6.0));
        }
    }

    #[test]
    fn same_seed_same_sound() {
        assert_eq!(play(AmbienceKind::Rain, 1), play(AmbienceKind::Rain, 1));
    }
}

//! Live playback. A thread renders ahead into a small ring; the sound card's
//! callback only copies out of it, so it never waits for anything.

use super::sleep::{SleepTimer, ease};
use crate::dsp::mixer::{Assets, Levels, Mixer};
use crate::dsp::{Glide, SAMPLE_RATE, Stereo};
use crate::model::Project;
use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How far ahead we render: small enough that sliders feel immediate.
const AHEAD_MS: usize = 90;
const BLOCK: usize = 256;

struct Settings {
    project: Project,
    assets: Assets,
    solo_voice: bool,
    changed: bool,
}

struct Shared {
    settings: Mutex<Settings>,
    playing: AtomicBool,
    lost_device: AtomicBool,
    sleep: Mutex<SleepTimer>,
    /// The sleep timer ended the sound, and nobody was told yet.
    fell_asleep: AtomicBool,
    frames: AtomicU64,
    /// How far the sound journey was moved ahead of the clock, in frames.
    skipped: AtomicI64,
    levels: Mutex<Levels>,
    problem: Mutex<Option<String>>,
}

impl Shared {
    fn journey_seconds(&self) -> f64 {
        let played = self.frames.load(Ordering::Relaxed) as i64;
        let at = played + self.skipped.load(Ordering::Relaxed);
        at.max(0) as f64 / f64::from(SAMPLE_RATE)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Player {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    pub fn new(project: &Project) -> Self {
        let shared = Shared {
            settings: Mutex::new(Settings {
                project: project.clone(),
                assets: Assets::default(),
                solo_voice: false,
                changed: true,
            }),
            playing: AtomicBool::new(false),
            lost_device: AtomicBool::new(false),
            sleep: Mutex::default(),
            fell_asleep: AtomicBool::new(false),
            frames: AtomicU64::new(0),
            skipped: AtomicI64::new(0),
            levels: Mutex::default(),
            problem: Mutex::default(),
        };
        Self {
            shared: Arc::new(shared),
            thread: None,
        }
    }

    pub fn set(&self, project: &Project, assets: &Assets, solo_voice: bool) {
        *lock(&self.shared.settings) = Settings {
            project: project.clone(),
            assets: assets.clone(),
            solo_voice,
            changed: true,
        };
    }

    /// Nothing runs while stopped: no thread, no sound device.
    pub fn play(&mut self) {
        self.stop();
        self.shared.playing.store(true, Ordering::Relaxed);
        self.shared.lost_device.store(false, Ordering::Relaxed);
        self.shared.frames.store(0, Ordering::Relaxed);
        self.shared.skipped.store(0, Ordering::Relaxed);
        self.shared.fell_asleep.store(false, Ordering::Relaxed);
        {
            let mut sleep = lock(&self.shared.sleep);
            *sleep = sleep.started(Instant::now());
        }
        lock(&self.shared.settings).changed = true;
        let shared = self.shared.clone();
        self.thread = Some(std::thread::spawn(move || {
            if let Err(error) = run(&shared) {
                *lock(&shared.problem) = Some(format!("{error:#}"));
            }
            shared.playing.store(false, Ordering::Relaxed);
            *lock(&shared.levels) = Levels::default();
        }));
    }

    pub fn stop(&mut self) {
        self.shared.playing.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // It has nothing left to report.
            let _ = thread.join();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    pub fn seconds(&self) -> f64 {
        self.shared.frames.load(Ordering::Relaxed) as f64 / f64::from(SAMPLE_RATE)
    }

    /// How far along the sound journey is.
    pub fn journey_seconds(&self) -> f64 {
        self.shared.journey_seconds()
    }

    /// Moves the sound journey, while the clock and the voice run on.
    pub fn jump_to(&self, seconds: f64) {
        let played = self.shared.frames.load(Ordering::Relaxed) as i64;
        let wanted = (seconds * f64::from(SAMPLE_RATE)) as i64;
        let skipped = wanted - played;
        self.shared.skipped.store(skipped, Ordering::Relaxed);
    }

    /// Stops the sound after `length`. While playing, it counts from now.
    pub fn set_sleep(&self, length: Option<Duration>) {
        let timer = SleepTimer::new(length, self.is_playing(), Instant::now());
        *lock(&self.shared.sleep) = timer;
    }

    pub fn sleep_length(&self) -> Option<Duration> {
        lock(&self.shared.sleep).length()
    }

    /// `None` when nothing plays or no timer is set.
    pub fn sleep_left(&self) -> Option<Duration> {
        let timer = *lock(&self.shared.sleep);
        timer.left(Instant::now()).filter(|_| self.is_playing())
    }

    /// True once after the sleep timer has ended the sound.
    pub fn take_fell_asleep(&self) -> bool {
        self.shared.fell_asleep.swap(false, Ordering::Relaxed)
    }

    pub fn levels(&self) -> Levels {
        *lock(&self.shared.levels)
    }

    pub fn take_problem(&self) -> Option<String> {
        lock(&self.shared.problem).take()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(shared: &Arc<Shared>) -> Result<()> {
    let device = cpal::default_host()
        .default_output_device()
        .context("No speakers or headphones were found.")?;
    let default = device
        .default_output_config()
        .context("The sound device did not answer.")?;
    let format = default.sample_format();
    let config: StreamConfig = default.into();
    let rate = config.sample_rate;
    let (mut ring, reader) = RingBuffer::<f32>::new(rate as usize * AHEAD_MS / 1000 * 2);
    let stream = match format {
        SampleFormat::F32 => open::<f32>(&device, config, reader, shared),
        SampleFormat::I16 => open::<i16>(&device, config, reader, shared),
        SampleFormat::I32 => open::<i32>(&device, config, reader, shared),
        other => bail!("This sound device uses a format the app cannot play ({other})."),
    }?;
    let mut mixer = {
        let settings = lock(&shared.settings);
        Mixer::new(&settings.project, &settings.assets)
    };
    let mut speed = RateMatch::new(SAMPLE_RATE, rate);
    let mut fade = Glide::new(0.0, 0.03);
    render(shared, &mut ring, &mut mixer, &mut speed, &mut fade, 1.0)?;
    stream.play().context("The sound device did not start.")?;
    let (mut volume, mut last) = (1.0, Instant::now());
    while shared.playing.load(Ordering::Relaxed) {
        if shared.lost_device.load(Ordering::Relaxed) {
            return Err(anyhow!(
                "The sound device was disconnected. Press play to continue."
            ));
        }
        let now = Instant::now();
        let timer = *lock(&shared.sleep);
        if timer.left(now).is_some_and(|left| left.is_zero()) {
            shared.fell_asleep.store(true, Ordering::Relaxed);
            break;
        }
        volume = ease(volume, timer.volume(now), now - last);
        last = now;
        render(shared, &mut ring, &mut mixer, &mut speed, &mut fade, volume)?;
        std::thread::sleep(Duration::from_millis(8));
    }
    // Glide to silence instead of cutting off.
    for _ in 0..15 {
        render(shared, &mut ring, &mut mixer, &mut speed, &mut fade, 0.0)?;
        std::thread::sleep(Duration::from_millis(16));
    }
    Ok(())
}

/// Fills the ring as far as it goes.
fn render(
    shared: &Shared,
    ring: &mut Producer<f32>,
    mixer: &mut Mixer,
    speed: &mut RateMatch,
    fade: &mut Glide,
    target: f32,
) -> Result<()> {
    while ring.slots() >= BLOCK * 2 {
        // Copy the settings out quickly; the window needs that lock too.
        let update = {
            let mut settings = lock(&shared.settings);
            std::mem::take(&mut settings.changed).then(|| {
                (
                    settings.project.clone(),
                    settings.assets.clone(),
                    settings.solo_voice,
                )
            })
        };
        if let Some((project, assets, solo)) = update {
            mixer.update(&project, &assets);
            mixer.set_solo_voice(solo);
        }
        mixer.travel_to(shared.journey_seconds());
        for _ in 0..BLOCK {
            let gain = fade.step(target);
            for s in speed.next(|| mixer.step()) {
                ring.push(s * gain).context("The sound buffer is full.")?;
            }
        }
        let made = (BLOCK as f64 * speed.step) as u64;
        shared.frames.fetch_add(made, Ordering::Relaxed);
        *lock(&shared.levels) = mixer.levels();
    }
    Ok(())
}

/// Reads the 48 kHz mix at whatever speed the sound device runs.
struct RateMatch {
    step: f64,
    position: f64,
    from: Stereo,
    to: Stereo,
}

impl RateMatch {
    fn new(source: u32, device: u32) -> Self {
        Self {
            step: f64::from(source) / f64::from(device.max(1)),
            position: 1.0,
            from: [0.0; 2],
            to: [0.0; 2],
        }
    }

    fn next(&mut self, mut source: impl FnMut() -> Stereo) -> Stereo {
        while self.position >= 1.0 {
            self.from = self.to;
            self.to = source();
            self.position -= 1.0;
        }
        let t = self.position as f32;
        self.position += self.step;
        [0, 1].map(|c| self.from[c] + (self.to[c] - self.from[c]) * t)
    }
}

fn open<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut reader: Consumer<f32>,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream> {
    let channels = usize::from(config.channels.max(1));
    let shared = shared.clone();
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        for frame in data.chunks_mut(channels) {
            // Take both ears or neither, so they can never swap.
            let pair = if reader.slots() >= 2 {
                [0; 2].map(|_: i32| reader.pop().unwrap_or(0.0))
            } else {
                [0.0; 2]
            };
            if let [only] = frame {
                *only = T::from_sample((pair[0] + pair[1]) * 0.5);
                continue;
            }
            for (i, out) in frame.iter_mut().enumerate() {
                *out = T::from_sample(pair.get(i).copied().unwrap_or(0.0));
            }
        }
    };
    let failed = move |error: cpal::Error| {
        // A late buffer is a tiny gap. Anything else means the device went away.
        if !matches!(
            error.kind(),
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
        ) {
            shared.lost_device.store(true, Ordering::Relaxed);
        }
    };
    device
        .build_output_stream(config, fill, failed, None)
        .context("Could not open the sound device.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_matching_keeps_pitch() {
        for (device, expected) in [(44_100u32, 44_100usize), (96_000, 96_000), (48_000, 48_000)] {
            let mut speed = RateMatch::new(SAMPLE_RATE, device);
            let mut taken = 0usize;
            for _ in 0..expected {
                speed.next(|| {
                    taken += 1;
                    [0.0; 2]
                });
            }
            assert!(taken.abs_diff(SAMPLE_RATE as usize) <= 2, "{device}");
        }
    }

    #[test]
    fn a_journey_can_be_moved_without_moving_the_clock() {
        let player = Player::new(&Project::default());
        player.shared.frames.store(480_000, Ordering::Relaxed);
        assert_eq!(player.journey_seconds(), 10.0);
        player.jump_to(300.0);
        assert_eq!(player.journey_seconds(), 300.0);
        player.shared.frames.store(528_000, Ordering::Relaxed);
        assert_eq!(player.journey_seconds(), 301.0);
        player.jump_to(0.0);
        assert_eq!(player.journey_seconds(), 0.0);
        assert_eq!(player.seconds(), 11.0);
    }

    #[test]
    fn stopping_without_playing_is_fine() {
        let mut player = Player::new(&Project::default());
        player.stop();
        assert!(!player.is_playing());
        assert_eq!(player.seconds(), 0.0);
    }
}

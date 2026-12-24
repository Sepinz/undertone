//! Records your own voice to a WAV file. The microphone is only open while a
//! recording runs.

use crate::prepare::MAX_VOICE_MINUTES;
use anyhow::{Context, Result, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Recorder {
    stop: Arc<AtomicBool>,
    /// Loudness right now, as f32 bits.
    level: Arc<AtomicU32>,
    started: Instant,
    thread: Option<JoinHandle<Result<PathBuf>>>,
}

impl Recorder {
    pub fn start(output: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let level = Arc::new(AtomicU32::new(0));
        let (flag, meter) = (stop.clone(), level.clone());
        let thread = std::thread::spawn(move || {
            let result = record(&output, &flag, &meter);
            wake();
            result.map(|()| output)
        });
        Self {
            stop,
            level,
            started: Instant::now(),
            thread: Some(thread),
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn seconds(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// The finished recording, or what went wrong, once it has ended.
    pub fn result(&mut self) -> Option<Result<PathBuf>> {
        if !self.thread.as_ref()?.is_finished() {
            return None;
        }
        let outcome = self.thread.take()?.join();
        Some(outcome.unwrap_or_else(|_| bail!("The recording stopped unexpectedly.")))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn record(output: &PathBuf, stop: &AtomicBool, level: &AtomicU32) -> Result<()> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No microphone was found.")?;
    let default = device.default_input_config().context(
        "The microphone did not answer. Check Settings, Privacy & security, Microphone.",
    )?;
    let format = default.sample_format();
    let config: StreamConfig = default.into();
    let (send, receive) = channel();
    let lost = Arc::new(AtomicBool::new(false));
    let stream = match format {
        SampleFormat::F32 => open::<f32>(&device, config, send, &lost),
        SampleFormat::I16 => open::<i16>(&device, config, send, &lost),
        SampleFormat::I32 => open::<i32>(&device, config, send, &lost),
        other => bail!("This microphone uses a format the app cannot read ({other})."),
    }?;
    stream.play().context("The microphone did not start.")?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: config.sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let limit = MAX_VOICE_MINUTES * 60 * config.sample_rate;
    let written = write_blocks(&receive, output, spec, limit, level, || {
        stop.load(Ordering::Relaxed) || lost.load(Ordering::Relaxed)
    })?;
    if written < config.sample_rate / 4 {
        std::fs::remove_file(output).context("Could not remove the empty recording.")?;
        ensure!(
            !lost.load(Ordering::Relaxed),
            "The microphone was disconnected."
        );
        bail!("Nothing was recorded. Hold the recording for at least a moment.");
    }
    Ok(())
}

fn write_blocks(
    receive: &Receiver<Vec<f32>>,
    output: &PathBuf,
    spec: hound::WavSpec,
    limit: u32,
    level: &AtomicU32,
    done: impl Fn() -> bool,
) -> Result<u32> {
    let mut wav = hound::WavWriter::create(output, spec).context("Could not save the recording")?;
    let mut written = 0;
    while !done() && written < limit {
        let block = match receive.recv_timeout(Duration::from_millis(100)) {
            Ok(block) => block,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let peak = block.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        level.store(peak.to_bits(), Ordering::Relaxed);
        for s in block.iter().take((limit - written) as usize) {
            wav.write_sample((s.clamp(-1.0, 1.0) * 32_767.0) as i16)?;
            written += 1;
        }
    }
    wav.finalize()?;
    Ok(written)
}

fn open<T>(
    device: &cpal::Device,
    config: StreamConfig,
    send: Sender<Vec<f32>>,
    lost: &Arc<AtomicBool>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let lost = lost.clone();
    let take = move |data: &[T], _: &cpal::InputCallbackInfo| {
        let mono = data
            .chunks(channels)
            .map(|f| f.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32)
            .collect();
        // Fails only after recording has ended.
        let _ = send.send(mono);
    };
    let failed = move |error: cpal::Error| {
        if !matches!(
            error.kind(),
            cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
        ) {
            lost.store(true, Ordering::Relaxed);
        }
    };
    device
        .build_input_stream(config, take, failed, None)
        .context("Could not open the microphone.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_playable_file_and_respects_the_limit() {
        let path =
            std::env::temp_dir().join(format!("undertone-test-rec-{}.wav", std::process::id()));
        let (send, receive) = channel();
        for _ in 0..10 {
            send.send(vec![0.5f32; 1_000]).unwrap();
        }
        drop(send);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let level = AtomicU32::new(0);
        let written = write_blocks(&receive, &path, spec, 4_500, &level, || false).unwrap();
        assert_eq!(written, 4_500);
        assert_eq!(hound::WavReader::open(&path).unwrap().len(), 4_500);
        assert_eq!(f32::from_bits(level.load(Ordering::Relaxed)), 0.5);
        std::fs::remove_file(path).unwrap();
    }
}

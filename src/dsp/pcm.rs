//! Plays a long audio file from disk in a seamless loop, a few kilobytes at a time.

use super::{NOMINAL_RMS, SR, Stereo};
use anyhow::{Context, Result, ensure};
use std::f32::consts::FRAC_PI_2;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const FRAME_BYTES: u64 = 4;

/// A decoded file on disk: 48 kHz, stereo, 16 bit, no header.
#[derive(Clone, Debug, PartialEq)]
pub struct PcmFile {
    pub path: PathBuf,
    pub frames: u64,
    /// Brings the file to the same loudness as the built-in sounds.
    pub gain: f32,
}

impl PcmFile {
    pub fn measure(path: &Path) -> Result<Self> {
        let file =
            File::open(path).with_context(|| format!("Could not open {}", path.display()))?;
        let frames = file.metadata()?.len() / FRAME_BYTES;
        ensure!(frames > 0, "There is no sound in that file.");
        let mut reader = BufReader::with_capacity(1 << 16, file);
        let (mut sum, mut count, mut peak) = (0.0f64, 0u64, 0.0f32);
        while let Some([l, r]) = read_frame(&mut reader) {
            let loud = l.abs().max(r.abs());
            peak = peak.max(loud);
            // Silence between sounds should not make the file seem quiet.
            if loud > 0.001 {
                sum += f64::from(l * l + r * r) / 2.0;
                count += 1;
            }
        }
        let rms = (sum / count.max(1) as f64).sqrt() as f32;
        let gain = if rms > 0.0 {
            (NOMINAL_RMS / rms).min(8.0).min(1.2 / peak)
        } else {
            1.0
        };
        Ok(Self {
            path: path.to_owned(),
            frames,
            gain,
        })
    }
}

fn read_frame(reader: &mut impl Read) -> Option<Stereo> {
    let mut b = [0u8; FRAME_BYTES as usize];
    reader.read_exact(&mut b).ok()?;
    let one = |i: usize| f32::from(i16::from_le_bytes([b[i], b[i + 1]])) / 32_768.0;
    Some([one(0), one(2)])
}

fn open_start(path: &Path) -> Option<BufReader<File>> {
    let mut reader = BufReader::with_capacity(1 << 15, File::open(path).ok()?);
    reader.seek(SeekFrom::Start(0)).ok()?;
    Some(reader)
}

#[derive(Debug)]
pub struct PcmLoop {
    pub source: PcmFile,
    main: Option<BufReader<File>>,
    /// The start of the file, fading in while the end fades out.
    incoming: Option<BufReader<File>>,
    position: u64,
    fade: u64,
}

impl PcmLoop {
    pub fn new(source: PcmFile) -> Self {
        let main = open_start(&source.path);
        let fade = (SR as u64 * 2).min(source.frames / 4);
        Self {
            source,
            main,
            incoming: None,
            position: 0,
            fade,
        }
    }

    pub fn step(&mut self) -> Stereo {
        let fade_from = self.source.frames - self.fade;
        if self.position == fade_from {
            self.incoming = open_start(&self.source.path);
        }
        let old = self.main.as_mut().and_then(read_frame).unwrap_or_default();
        let out = match self.incoming.as_mut().and_then(read_frame) {
            Some(new) => {
                let x = (self.position - fade_from) as f32 / self.fade as f32 * FRAC_PI_2;
                [0, 1].map(|c| old[c] * x.cos() + new[c] * x.sin())
            }
            None => old,
        };
        self.position += 1;
        if self.position >= self.source.frames {
            self.main = self
                .incoming
                .take()
                .or_else(|| open_start(&self.source.path));
            self.position = self.fade;
        }
        out.map(|s| s * self.source.gain)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn write(name: &str, frames: &[Stereo]) -> PathBuf {
        let file = format!("undertone-test-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(file);
        let bytes: Vec<u8> = frames
            .iter()
            .flatten()
            .flat_map(|s| ((s * 32_767.0) as i16).to_le_bytes())
            .collect();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn loops_without_a_gap_or_click() {
        let frames: Vec<Stereo> = (0..48_000)
            .map(|i| [(std::f32::consts::TAU * 200.0 * i as f32 / SR).sin() * 0.2; 2])
            .collect();
        let path = write("loop.pcm", &frames);
        let mut player = PcmLoop::new(PcmFile::measure(&path).unwrap());
        let out: Vec<f32> = (0..200_000).map(|_| player.step()[0]).collect();
        for pair in out.windows(2) {
            assert!((pair[1] - pair[0]).abs() < 0.02, "click at the seam");
        }
        for part in out.as_chunks::<24_000>().0 {
            assert!((rms(part) / NOMINAL_RMS - 1.0).abs() < 0.45);
        }
        drop(player);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tiny_empty_and_missing_files_are_survivable() {
        let tiny = write("tiny.pcm", &[[0.5, 0.5]]);
        let mut player = PcmLoop::new(PcmFile::measure(&tiny).unwrap());
        (0..10).for_each(|_| assert!(player.step()[0] > 0.0));
        drop(player);
        std::fs::remove_file(&tiny).unwrap();
        let empty = write("empty.pcm", &[]);
        assert!(PcmFile::measure(&empty).is_err());
        std::fs::remove_file(empty).unwrap();
        let gone = PcmFile {
            path: tiny,
            frames: 100,
            gain: 1.0,
        };
        assert_eq!(PcmLoop::new(gone).step(), [0.0, 0.0]);
    }
}

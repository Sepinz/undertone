//! Runs ffmpeg, which reads and writes the media files.

use crate::dsp::SAMPLE_RATE;
use crate::visual::schedule::FPS;
use anyhow::{Context, Result, anyhow, bail, ensure};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

pub const MISSING: &str = "This needs ffmpeg, a free media tool. Install it by running \
    \"winget install Gyan.FFmpeg\" in a terminal, then try again.";

/// Finds the ffmpeg that came with the installer, one on this computer, or one
/// next to the app. The app may run from a downloads folder, so what lies right
/// beside it is only the last choice.
pub fn find() -> Option<PathBuf> {
    static FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if found.is_none() {
        let beside = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_owned));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let links = std::env::var_os("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join("Microsoft/WinGet/Links"));
        let bundled = beside.as_ref().map(|folder| folder.join("tools"));
        // First choice when installed, but not in a folder full of downloads.
        let first = bundled.clone().filter(|_| is_installed(beside.as_deref()));
        *found = first
            .into_iter()
            .chain(std::env::split_paths(&path))
            .chain(links)
            .chain(bundled)
            .chain(beside)
            // Never run something from a relative PATH entry.
            .filter(|folder| folder.is_absolute())
            .map(|folder| folder.join("ffmpeg.exe"))
            .find(|exe| exe.is_file());
    }
    found.clone()
}

/// Whether `folder` is where the installer puts the app.
fn is_installed(folder: Option<&Path>) -> bool {
    let programs = std::env::var_os("LOCALAPPDATA")
        .map(|local| PathBuf::from(local).join("Programs/Undertone"));
    let real = |path: &Path| path.canonicalize().ok();
    folder
        .and_then(real)
        .is_some_and(|folder| programs.as_deref().and_then(real) == Some(folder))
}

fn command() -> Result<Command> {
    let mut command = Command::new(find().ok_or_else(|| anyhow!(MISSING))?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
    Ok(command)
}

/// Plain media files only. Playlists can point at other files and computers,
/// even when they are renamed to look like a song.
const FORMATS: &str = "mov,matroska,mp3,wav,flac,ogg,aac,asf,avi";

/// Adds a file the user picked.
fn add_input<'c>(command: &'c mut Command, file: &Path) -> Result<&'c mut Command> {
    ensure!(
        file.is_absolute() && file.is_file(),
        "{} is not there any more.",
        file.display()
    );
    Ok(command
        .args(["-protocol_whitelist", "file"])
        .args(["-format_whitelist", FORMATS, "-i"])
        .arg(file))
}

/// A running ffmpeg. Dropping it stops the process, so a cancelled export
/// never leaves one behind.
pub struct Job {
    child: Child,
    errors: Option<JoinHandle<String>>,
}

impl Job {
    fn start(command: &mut Command) -> Result<Self> {
        let mut child = command
            .stderr(Stdio::piped())
            .spawn()
            .context("Could not start ffmpeg")?;
        let mut stderr = child.stderr.take().context("ffmpeg has no error output")?;
        // Read on its own thread, or a chatty ffmpeg would block for ever.
        let errors = std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 2048];
            while let Ok(n @ 1..) = stderr.read(&mut chunk) {
                kept.extend_from_slice(&chunk[..n]);
                let extra = kept.len().saturating_sub(8192);
                kept.drain(..extra);
            }
            String::from_utf8_lossy(&kept).into_owned()
        });
        Ok(Self {
            child,
            errors: Some(errors),
        })
    }

    /// Waits for the end, and turns a failure into ffmpeg's own last words.
    pub fn finish(mut self, cancel: &AtomicBool) -> Result<()> {
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if cancel.load(Ordering::Relaxed) {
                bail!("Cancelled");
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        let said = self
            .errors
            .take()
            .and_then(|e| e.join().ok())
            .unwrap_or_default();
        if status.success() {
            return Ok(());
        }
        let reason = said.lines().rev().find(|l| !l.trim().is_empty());
        bail!(
            "ffmpeg stopped: {}",
            reason.unwrap_or("no reason given").trim()
        )
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // Already finished is fine; there is nothing more to stop.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An ffmpeg that we feed. Dropping `input` tells it there is no more.
pub struct Encoder {
    pub input: ChildStdin,
    pub job: Job,
}

impl Encoder {
    fn start(command: &mut Command) -> Result<Self> {
        let mut job = Job::start(command.stdin(Stdio::piped()).stdout(Stdio::null()))?;
        let input = job.child.stdin.take().context("ffmpeg takes no input")?;
        Ok(Self { input, job })
    }

    pub fn finish(self, cancel: &AtomicBool) -> Result<()> {
        drop(self.input);
        self.job.finish(cancel)
    }

    /// Sends data; if ffmpeg has gone, reports why instead of "broken pipe".
    pub fn send(mut self, data: &[u8], cancel: &AtomicBool) -> Result<Self> {
        match self.input.write_all(data) {
            Ok(()) => Ok(self),
            Err(error) => {
                self.finish(cancel)?;
                Err(error).context("ffmpeg stopped early")
            }
        }
    }
}

/// Raw RGBA frames in, H.264 out. No B-frames and closed groups, so the result
/// can be repeated end to end without re-encoding.
pub fn picture_encoder(width: u32, height: u32, output: &Path) -> Result<Encoder> {
    let mut command = command()?;
    command
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}"), "-r", &FPS.to_string()])
        .args(["-i", "pipe:0", "-an"])
        .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv"])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"])
        .args(["-bf", "0", "-g", "60", "-flags", "+cgop"])
        .args(["-pix_fmt", "yuv420p", "-video_track_timescale", "30000"])
        .args(["-colorspace", "bt709", "-color_primaries", "bt709"])
        .args(["-color_trc", "bt709"])
        .arg(output);
    Encoder::start(&mut command)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Aac,
    Mp3,
}

/// Raw stereo f32 in, finished file out. With `picture`, that video is repeated
/// under the sound for the whole length.
pub fn sound_encoder(
    codec: Codec,
    picture: Option<&Path>,
    seconds: f64,
    title: &str,
    output: &Path,
) -> Result<Encoder> {
    let mut command = command()?;
    if let Some(picture) = picture {
        command.args(["-stream_loop", "-1", "-i"]).arg(picture);
    }
    command
        .args(["-f", "f32le", "-ar", &SAMPLE_RATE.to_string(), "-ac", "2"])
        .args(["-i", "pipe:0"]);
    if picture.is_some() {
        command.args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"]);
    }
    // The cutoff keeps the silent voice, which sits between 17.5 and 20 kHz.
    match codec {
        Codec::Aac => command.args(["-c:a", "aac", "-b:a", "256k", "-cutoff", "20000"]),
        Codec::Mp3 => command.args(["-c:a", "libmp3lame", "-b:a", "320k", "-cutoff", "20000"]),
    };
    command
        .args(["-t", &format!("{seconds:.6}")])
        .args(["-metadata", &format!("title={title}")]);
    if codec == Codec::Aac {
        command.args(["-movflags", "+faststart"]);
    }
    command.arg(output);
    Encoder::start(&mut command)
}

/// Decodes any audio or video file's sound to 48 kHz 16-bit samples on disk.
pub fn decode_sound(
    input: &Path,
    channels: u8,
    max_seconds: Option<u32>,
    output: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    let mut command = command()?;
    add_input(&mut command, input)?
        .args(["-map", "0:a:0", "-vn", "-ac", &channels.to_string()])
        .args(["-ar", &SAMPLE_RATE.to_string(), "-f", "s16le"]);
    if let Some(seconds) = max_seconds {
        command.args(["-t", &seconds.to_string()]);
    }
    command
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    Job::start(&mut command)?.finish(cancel)
}

/// Frames of the user's own video, cropped to fill, repeating for ever.
pub struct Film {
    output: ChildStdout,
    _job: Job,
    frame: Vec<u8>,
}

impl Film {
    pub fn open(input: &Path, width: u32, height: u32) -> Result<Self> {
        let mut command = command()?;
        command.args(["-stream_loop", "-1"]);
        let filter = format!(
            "fps={FPS},scale={width}:{height}:force_original_aspect_ratio=increase,\
             crop={width}:{height}"
        );
        add_input(&mut command, input)?
            .args(["-map", "0:v:0", "-an", "-vf", &filter])
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let mut job = Job::start(&mut command)?;
        let output = job.child.stdout.take().context("ffmpeg has no output")?;
        Ok(Self {
            output,
            _job: job,
            frame: vec![0; (width * height * 4) as usize],
        })
    }

    pub fn next_frame(&mut self) -> Result<&[u8]> {
        self.output
            .read_exact(&mut self.frame)
            .context("That video could not be read.")?;
        Ok(&self.frame)
    }
}

/// How long a media file is, read from ffmpeg's description of it.
pub fn seconds_of(input: &Path) -> Result<f64> {
    let mut command = Command::new(find().ok_or_else(|| anyhow!(MISSING))?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command.args(["-hide_banner", "-nostdin"]);
    let output = add_input(&mut command, input)?
        .stdin(Stdio::null())
        .output()?;
    parse_duration(&String::from_utf8_lossy(&output.stderr))
        .with_context(|| format!("{} has no readable length.", input.display()))
}

fn parse_duration(text: &str) -> Option<f64> {
    let after = text.split("Duration: ").nth(1)?;
    let mut parts = after.split(',').next()?.trim().split(':');
    let mut next = || parts.next()?.parse::<f64>().ok();
    let (h, m, s) = (next()?, next()?, next()?);
    Some(h * 3600.0 + m * 60.0 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_length_line() {
        let text = "Input #0, mov\n  Duration: 01:02:03.50, start: 0.0, bitrate: 1 kb/s";
        assert_eq!(parse_duration(text), Some(3723.5));
        assert_eq!(parse_duration("  Duration: N/A, start"), None);
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn missing_and_relative_files_are_refused() {
        let no = AtomicBool::new(false);
        let out = std::env::temp_dir().join("undertone-never.pcm");
        for input in [
            "C:\\no\\such\\file.mp3",
            "http://example.com/a.mp3",
            "x.mp3",
        ] {
            assert!(decode_sound(Path::new(input), 2, None, &out, &no).is_err());
        }
        assert!(!out.exists());
    }
}

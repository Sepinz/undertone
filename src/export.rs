//! Makes the finished file.
//!
//! A long video is not drawn frame by frame. One seamless loop is drawn, then
//! repeated without re-encoding under the full-length sound.

use crate::dsp::mixer::{Assets, Mixer, fade_gain};
use crate::dsp::{SAMPLE_RATE, SR};
use crate::ffmpeg::{self, Codec, Encoder, Film, Moving};
use crate::model::{AmbienceKind, Backdrop, Format, Project, VoiceSource};
use crate::visual::schedule::FPS;
use crate::visual::show::{Part, Show};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const BLOCK: usize = 4096;
/// Frames between two steps of a sound journey, far too small to hear.
const TRAVEL_EVERY: u64 = 256;
/// How long the user's own video blends into its beginning.
const FILM_BLEND: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Picture,
    Sound,
}

/// Deletes an unfinished file unless the export completes.
struct Unfinished(Option<PathBuf>);

impl Unfinished {
    fn path(&self) -> &Path {
        self.0.as_deref().expect("taken only by keep_as")
    }

    fn keep_as(mut self, target: &Path) -> Result<()> {
        let Some(path) = self.0.take() else {
            return Ok(());
        };
        if std::fs::rename(&path, target).is_ok() {
            return Ok(());
        }
        // Hours of work may be in there, so it is kept under another name.
        let other = free_name(target);
        std::fs::rename(&path, &other).inspect_err(|_| drop(std::fs::remove_file(&path)))?;
        bail!(
            "{} is open in another app, so your export was saved as {}.",
            target.display(),
            other.file_name().unwrap_or_default().display()
        )
    }
}

/// "Calm.mp4" becomes "Calm 2.mp4", or the first number that is not taken.
fn free_name(target: &Path) -> PathBuf {
    let stem = target.file_stem().unwrap_or_default().display();
    let extension = target.extension().unwrap_or_default().display();
    (2u32..)
        .map(|n| target.with_file_name(format!("{stem} {n}.{extension}")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| target.to_owned())
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub struct Export<'x> {
    pub project: &'x Project,
    pub assets: &'x Assets,
    pub target: &'x Path,
    pub progress: &'x dyn Fn(Stage, f32),
    pub cancel: &'x AtomicBool,
}

impl Export<'_> {
    pub fn run(&self) -> Result<()> {
        let project = self.project.sanitized();
        self.check(&project)?;
        let part = self.unfinished()?;
        match project.format {
            Format::Wav => self.wav(&project, part.path())?,
            Format::M4a => self.encoded(&project, Codec::Aac, None, part.path())?,
            Format::Mp3 => self.encoded(&project, Codec::Mp3, None, part.path())?,
            Format::Mp4 => {
                let picture = self.picture(&project)?;
                self.encoded(&project, Codec::Aac, Some(picture.moving()), part.path())?;
            }
        }
        self.stop_if_cancelled()?;
        part.keep_as(self.target)
    }

    fn check(&self, project: &Project) -> Result<()> {
        if project.format == Format::Wav {
            let bytes = total_frames(project) * 4 + 1024;
            ensure!(
                bytes < u64::from(u32::MAX),
                "WAV files stop at about 6 hours. Choose M4A for something this long."
            );
        } else {
            ensure!(ffmpeg::find().is_some(), ffmpeg::MISSING);
        }
        let used = project
            .all_ambience()
            .filter_map(|layer| match &layer.kind {
                AmbienceKind::File(path) => Some(path),
                _ => None,
            });
        for path in used {
            ensure!(
                self.assets.files.contains_key(path),
                "{} is not ready or could not be read.",
                path.display()
            );
        }
        self.check_sounds()?;
        let words = &project.words;
        let wants_voice =
            words.enabled && (words.source != VoiceSource::Spoken || !words.lines().is_empty());
        ensure!(
            !wants_voice || !self.assets.voice.is_empty(),
            "The voice is not ready. Check the Words tab."
        );
        ensure!(
            !source_files(project).iter().any(|s| same(s, self.target)),
            "That would overwrite a file this project uses. Choose another name."
        );
        Ok(())
    }

    /// Without its unpacked copy, a sound would silently go missing.
    fn check_sounds(&self) -> Result<()> {
        ensure!(
            self.assets.files.values().all(|pcm| pcm.path.is_file()),
            "One of your sounds was cleaned up by Windows. Restart the app and try again."
        );
        Ok(())
    }

    /// The file being written, next to where the finished one will go.
    fn unfinished(&self) -> Result<Unfinished> {
        let folder = self.target.parent().context("Choose where to save it.")?;
        ensure!(folder.is_dir(), "{} does not exist.", folder.display());
        let extension = self.target.extension().unwrap_or_default();
        let name = format!(".undertone-{}.{}", unique(), Path::new(extension).display());
        Ok(Unfinished(Some(folder.join(name))))
    }

    fn stop_if_cancelled(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            bail!("Cancelled");
        }
        Ok(())
    }

    /// Renders the whole sound in blocks and hands each one to `take`.
    fn sound(&self, project: &Project, mut take: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
        let total = total_frames(project);
        let mut mixer = Mixer::new(project, self.assets);
        // Let the filters and the voice level settle before the first sample.
        for _ in 0..SAMPLE_RATE / 2 {
            mixer.step();
        }
        mixer.restart_voice();
        let mut block = Vec::with_capacity(BLOCK * 2);
        for frame in 0..total {
            if frame % TRAVEL_EVERY == 0 {
                mixer.travel_to(frame as f64 / f64::from(SR));
            }
            let gain = fade_gain(frame, total, project.fade_seconds);
            block.extend(mixer.step().map(|s| s * gain));
            if block.len() == BLOCK * 2 || frame + 1 == total {
                self.stop_if_cancelled()?;
                take(&block)?;
                block.clear();
                (self.progress)(Stage::Sound, (frame + 1) as f32 / total as f32);
            }
        }
        self.check_sounds()
    }

    fn wav(&self, project: &Project, output: &Path) -> Result<()> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(output, spec).context("Could not write there")?;
        self.sound(project, |block| {
            for s in block {
                wav.write_sample((s.clamp(-1.0, 1.0) * 32_767.0).round() as i16)?;
            }
            Ok(())
        })?;
        Ok(wav.finalize()?)
    }

    fn encoded(
        &self,
        project: &Project,
        codec: Codec,
        picture: Option<Moving>,
        output: &Path,
    ) -> Result<()> {
        let seconds = total_frames(project) as f64 / f64::from(SR);
        let mut encoder = Some(ffmpeg::sound_encoder(
            codec,
            picture,
            seconds,
            &project.name,
            output,
        )?);
        let mut bytes = Vec::with_capacity(BLOCK * 8);
        self.sound(project, |block| {
            bytes.clear();
            bytes.extend(block.iter().flat_map(|s| s.to_le_bytes()));
            let current: Encoder = encoder.take().context("The encoder is gone")?;
            encoder = Some(current.send(&bytes, self.cancel)?);
            Ok(())
        })?;
        encoder.context("The encoder is gone")?.finish(self.cancel)
    }

    /// Draws everything that has to be drawn, once.
    fn picture(&self, project: &Project) -> Result<Drawn> {
        let (width, height) = project.frame_size.pixels();
        let lines = if project.words.enabled {
            project.words.lines()
        } else {
            Vec::new()
        };
        let (size, total) = ((width, height), project.picture_frames());
        let mut show = Show::new(&project.picture, project.shades(), &lines, size, total)?;
        let mut film = match &project.picture.backdrop {
            Backdrop::Video(path) => {
                let frames = (ffmpeg::seconds_of(path)? * f64::from(FPS)) as u32;
                let usable = frames.saturating_sub(FILM_BLEND).max(FPS);
                show.fit_film(usable);
                Some(LoopedFilm::open(
                    path,
                    width,
                    height,
                    usable,
                    show.loop_frames(),
                )?)
            }
            _ => None,
        };
        let parts = show.parts();
        let whole = Part {
            start: 0,
            frames: show.loop_frames().min(total),
            times: 1,
        };
        let needed = parts.clone().unwrap_or_else(|| vec![whole]);
        let mut videos: Vec<(Part, Unfinished)> = Vec::new();
        let mut done = 0;
        let count: u32 = distinct(&needed).map(|part| part.frames).sum();
        for part in distinct(&needed) {
            let video = temporary("mp4");
            self.draw_part(
                &mut show,
                *part,
                film.as_mut(),
                size,
                video.path(),
                &mut || {
                    done += 1;
                    (self.progress)(Stage::Picture, done as f32 / count as f32);
                },
            )?;
            videos.push((*part, video));
        }
        Drawn::new(parts, videos)
    }

    fn draw_part(
        &self,
        show: &mut Show,
        part: Part,
        mut film: Option<&mut LoopedFilm>,
        (width, height): (u32, u32),
        output: &Path,
        drawn: &mut dyn FnMut(),
    ) -> Result<()> {
        let mut encoder = ffmpeg::picture_encoder(width, height, output)?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for frame in part.start..part.start + part.frames {
            self.stop_if_cancelled()?;
            let under = match &mut film {
                Some(film) => Some(film.next_frame()?),
                None => None,
            };
            show.render(frame, under, &mut pixels)?;
            encoder = encoder.send(&pixels, self.cancel)?;
            drawn();
        }
        encoder.finish(self.cancel)
    }
}

/// The picture as files that wait to be put under the sound.
struct Drawn {
    videos: Vec<(Part, Unfinished)>,
    /// The order to play them in, unless there is only one that repeats.
    list: Option<Unfinished>,
}

impl Drawn {
    fn new(parts: Option<Vec<Part>>, videos: Vec<(Part, Unfinished)>) -> Result<Self> {
        let Some(parts) = parts else {
            return Ok(Self { videos, list: None });
        };
        let order = parts.iter().flat_map(|part| {
            let video = videos.iter().find(|(drawn, _)| looks_like(drawn, part));
            let video = video.map(|(_, video)| video.path());
            std::iter::repeat_n(video, part.times as usize).flatten()
        });
        let list = temporary("txt");
        std::fs::write(list.path(), ffmpeg::list_of(order)?)?;
        Ok(Self {
            videos,
            list: Some(list),
        })
    }

    fn moving(&self) -> Moving<'_> {
        match &self.list {
            Some(list) => Moving::List(list.path()),
            None => Moving::Loop(self.videos[0].1.path()),
        }
    }
}

/// The same frames, however often they repeat.
fn looks_like(one: &Part, two: &Part) -> bool {
    (one.start, one.frames) == (two.start, two.frames)
}

fn distinct(parts: &[Part]) -> impl Iterator<Item = &Part> {
    parts
        .iter()
        .enumerate()
        .filter(|(i, part)| !parts[..*i].iter().any(|seen| looks_like(seen, part)))
        .map(|(_, part)| part)
}

fn temporary(extension: &str) -> Unfinished {
    let name = format!("undertone-loop-{}.{extension}", unique());
    Unfinished(Some(std::env::temp_dir().join(name)))
}

/// The user's video, as often as the loop needs it. Every end is blended into the
/// next beginning, also where the whole loop starts again.
struct LoopedFilm<'p> {
    path: &'p Path,
    size: (u32, u32),
    main: Film,
    start: Option<Film>,
    frame: u32,
    loop_frames: u32,
    /// How many times the video plays in one loop.
    rounds: u32,
    round: u32,
    mixed: Vec<u8>,
}

impl<'p> LoopedFilm<'p> {
    fn open(
        path: &'p Path,
        width: u32,
        height: u32,
        usable: u32,
        loop_frames: u32,
    ) -> Result<Self> {
        let mut main = Film::open(path, width, height)?;
        // The loop starts a little way in; the opening is what the end blends to.
        for _ in 0..FILM_BLEND {
            main.next_frame()?;
        }
        Ok(Self {
            path,
            size: (width, height),
            main,
            start: None,
            frame: 0,
            loop_frames,
            rounds: loop_frames.div_ceil(usable).max(1),
            round: 1,
            mixed: Vec::new(),
        })
    }

    fn next_frame(&mut self) -> Result<&[u8]> {
        let end = u64::from(self.loop_frames) * u64::from(self.round) / u64::from(self.rounds);
        let end = end as u32;
        if self.frame == end
            && let Some(start) = self.start.take()
        {
            // The new beginning has been blended in, so carry on with that one.
            self.main = start;
            self.round += 1;
            return self.next_frame();
        }
        let into = (self.frame + FILM_BLEND).checked_sub(end);
        self.frame += 1;
        let current = self.main.next_frame()?;
        let Some(into) = into else {
            return Ok(current);
        };
        if self.start.is_none() {
            self.start = Some(Film::open(self.path, self.size.0, self.size.1)?);
        }
        let start = self.start.as_mut().context("just opened")?.next_frame()?;
        let part = (into + 1) * 256 / (FILM_BLEND + 1);
        self.mixed.clear();
        self.mixed
            .extend(current.iter().zip(start).map(|(old, new)| {
                ((u32::from(*old) * (256 - part) + u32::from(*new) * part) >> 8) as u8
            }));
        Ok(&self.mixed)
    }
}

pub fn total_frames(project: &Project) -> u64 {
    (project.seconds() * f64::from(SAMPLE_RATE)).round() as u64
}

fn unique() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{n}", std::process::id())
}

fn source_files(project: &Project) -> Vec<PathBuf> {
    let sounds = project
        .all_ambience()
        .filter_map(|layer| match &layer.kind {
            AmbienceKind::File(path) => Some(path.clone()),
            _ => None,
        });
    let voice = match &project.words.source {
        VoiceSource::File(path) => Some(path.clone()),
        VoiceSource::Spoken => None,
    };
    let picture = match &project.picture.backdrop {
        Backdrop::Image(path) | Backdrop::Video(path) => vec![path.clone()],
        Backdrop::Photos => project.picture.photos.clone(),
        _ => Vec::new(),
    };
    sounds.chain(voice).chain(picture).collect()
}

fn same(one: &Path, two: &Path) -> bool {
    match (one.canonicalize(), two.canonicalize()) {
        (Ok(one), Ok(two)) => one == two,
        _ => one == two,
    }
}

/// An export running on its own thread.
pub struct Running {
    pub target: PathBuf,
    state: Arc<Mutex<(Stage, f32)>>,
    cancel: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<()>>>,
}

impl Running {
    pub fn start(
        project: Project,
        assets: Assets,
        target: PathBuf,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let state = Arc::new(Mutex::new((Stage::Picture, 0.0)));
        let cancel = Arc::new(AtomicBool::new(false));
        let (shared, stop, path) = (state.clone(), cancel.clone(), target.clone());
        let thread = std::thread::spawn(move || {
            let progress = |stage, fraction| {
                *shared.lock().unwrap_or_else(|e| e.into_inner()) = (stage, fraction);
            };
            let result = Export {
                project: &project,
                assets: &assets,
                target: &path,
                progress: &progress,
                cancel: &stop,
            }
            .run();
            wake();
            result
        });
        Self {
            target,
            state,
            cancel,
            thread: Some(thread),
        }
    }

    pub fn progress(&self) -> (Stage, f32) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The result, once there is one.
    pub fn result(&mut self) -> Option<Result<()>> {
        if !self.thread.as_ref()?.is_finished() {
            return None;
        }
        let outcome = self.thread.take()?.join();
        Some(outcome.unwrap_or_else(|_| bail!("The export stopped unexpectedly.")))
    }
}

impl Drop for Running {
    /// Closing the app mid-export stops ffmpeg and clears the partial file.
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

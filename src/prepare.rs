//! Slow work before sound can play: speaking lines and decoding files. Runs on
//! its own thread and only redoes what changed.

use crate::dsp::SAMPLE_RATE;
use crate::dsp::mixer::Assets;
use crate::dsp::pcm::PcmFile;
use crate::dsp::voice::Clip;
use crate::ffmpeg;
use crate::model::{AmbienceKind, Project, VoiceSource};
use crate::speech::{Speaker, trim_silence};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// Your own voice recordings are held in memory, so they have a limit.
pub const MAX_VOICE_MINUTES: u32 = 15;
/// Your own sounds wait unpacked on the disk, about 0.7 GB for every hour.
/// Longer ones repeat after this.
pub const MAX_SOUND_HOURS: u32 = 3;

/// The parts of a project that need preparing. Equal keys mean nothing to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Needs {
    lines: Vec<String>,
    source: VoiceSource,
    voice_id: String,
    speed: f32,
    files: Vec<PathBuf>,
}

impl Needs {
    pub fn of(project: &Project) -> Self {
        let words = &project.words;
        let spoken = words.enabled && words.source == VoiceSource::Spoken;
        let files = project
            .ambience
            .iter()
            .filter_map(|layer| match &layer.kind {
                AmbienceKind::File(path) => Some(path.clone()),
                _ => None,
            });
        Self {
            lines: if spoken {
                words.lines().into_iter().map(str::to_owned).collect()
            } else {
                Vec::new()
            },
            source: if words.enabled {
                words.source.clone()
            } else {
                VoiceSource::Spoken
            },
            voice_id: words.voice_id.clone(),
            speed: words.speed,
            files: files.collect(),
        }
    }
}

pub struct Prepared {
    pub needs: Needs,
    pub assets: Assets,
    pub problems: Vec<String>,
}

#[derive(Default)]
struct Workshop {
    speaker: Option<Speaker>,
    /// Spoken lines, for the voice and speed in `spoken_with`.
    lines: HashMap<String, Clip>,
    spoken_with: (String, u32),
    voice_file: Option<(u64, Clip)>,
    files: HashMap<PathBuf, (u64, PcmFile)>,
}

impl Workshop {
    /// `None` when `stop` was raised because something newer is wanted.
    fn prepare(&mut self, needs: &Needs, stop: &AtomicBool) -> Option<Prepared> {
        let mut problems = Vec::new();
        let voice = match self.voice(needs, stop) {
            Ok(voice) => voice?,
            Err(error) => {
                problems.push(format!("Voice: {error:#}"));
                Vec::new()
            }
        };
        let mut files = HashMap::new();
        for path in &needs.files {
            match self.file(path, stop) {
                Ok(pcm) => drop(files.insert(path.clone(), pcm)),
                Err(_) if stop.load(Ordering::Relaxed) => return None,
                Err(error) => problems.push(format!("{}: {error:#}", name_of(path))),
            }
        }
        self.files.retain(|path, _| needs.files.contains(path));
        Some(Prepared {
            needs: needs.clone(),
            assets: Assets {
                voice: voice.into(),
                files: Arc::new(files),
            },
            problems,
        })
    }

    fn voice(&mut self, needs: &Needs, stop: &AtomicBool) -> Result<Option<Vec<Clip>>> {
        if let VoiceSource::File(path) = &needs.source {
            let clip = self.voice_file(path, stop);
            return match clip {
                Err(_) if stop.load(Ordering::Relaxed) => Ok(None),
                other => other.map(|clip| Some(vec![clip])),
            };
        }
        let style = (needs.voice_id.clone(), needs.speed.to_bits());
        if self.spoken_with != style {
            self.lines.clear();
            self.spoken_with = style;
        }
        let mut clips = Vec::with_capacity(needs.lines.len());
        for line in &needs.lines {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if let Some(clip) = self.lines.get(line) {
                clips.push(clip.clone());
                continue;
            }
            let speaker = match self.speaker.take() {
                Some(speaker) => speaker,
                None => Speaker::new()?,
            };
            let clip = Clip::new(&speaker.speak(line, &needs.voice_id, needs.speed)?);
            self.speaker = Some(speaker);
            self.lines.insert(line.clone(), clip.clone());
            clips.push(clip);
        }
        self.lines.retain(|line, _| needs.lines.contains(line));
        Ok(Some(clips))
    }

    fn voice_file(&mut self, path: &Path, stop: &AtomicBool) -> Result<Clip> {
        let print = fingerprint(path)?;
        if let Some((old, clip)) = &self.voice_file
            && *old == print
        {
            return Ok(clip.clone());
        }
        let raw = cache_folder()?.join(format!("{print:016x}-voice.pcm"));
        // One second more than allowed, to notice when a file is too long.
        let limit = MAX_VOICE_MINUTES * 60 + 1;
        ffmpeg::decode_sound(path, 1, Some(limit), &raw, stop)?;
        let bytes = std::fs::read(&raw)?;
        std::fs::remove_file(&raw)?;
        ensure!(
            bytes.len() / 2 <= (MAX_VOICE_MINUTES * 60 * SAMPLE_RATE) as usize,
            "that recording is longer than {MAX_VOICE_MINUTES} minutes. Use a shorter one; it repeats."
        );
        let samples: Vec<f32> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
            .collect();
        let spoken = trim_silence(&samples);
        ensure!(!spoken.is_empty(), "that recording is silent.");
        let clip = Clip::new(spoken);
        self.voice_file = Some((print, clip.clone()));
        Ok(clip)
    }

    fn file(&mut self, path: &Path, stop: &AtomicBool) -> Result<PcmFile> {
        let print = fingerprint(path)?;
        if let Some((old, pcm)) = self.files.get(path)
            && *old == print
            && pcm.path.is_file()
        {
            return Ok(pcm.clone());
        }
        let raw = cache_folder()?.join(format!("{print:016x}.pcm"));
        if !raw.is_file() {
            // Decode to another name first, so a half-done file is never used.
            let part = raw.with_extension(format!("{}.part", std::process::id()));
            let decoded = ffmpeg::decode_sound(path, 2, Some(MAX_SOUND_HOURS * 3600), &part, stop);
            if let Err(error) = decoded {
                let _ = std::fs::remove_file(&part);
                return Err(error);
            }
            std::fs::rename(&part, &raw)?;
        } else if let Ok(used) = std::fs::File::options().append(true).open(&raw) {
            // Mark it as used, so tidying leaves it for another week.
            let _ = used.set_modified(SystemTime::now());
        }
        let pcm = PcmFile::measure(&raw)?;
        self.files.insert(path.to_owned(), (print, pcm.clone()));
        Ok(pcm)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Changes when the file is replaced or edited.
fn fingerprint(path: &Path) -> Result<u64> {
    let info = std::fs::metadata(path).context("the file is not there any more.")?;
    let mut hasher = DefaultHasher::new();
    (path, info.len(), info.modified().ok()).hash(&mut hasher);
    Ok(hasher.finish())
}

fn cache_folder() -> Result<PathBuf> {
    let folder = std::env::temp_dir().join("undertone-cache");
    std::fs::create_dir_all(&folder).context("could not make a folder for temporary files")?;
    Ok(folder)
}

/// Removes our own decoded files that have not been touched for a week.
pub fn tidy_cache() {
    const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
    let Ok(entries) = cache_folder().and_then(|f| Ok(std::fs::read_dir(f)?)) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry
            .path()
            .extension()
            .is_some_and(|e| e == "pcm" || e == "part");
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
            SystemTime::now()
                .duration_since(t)
                .is_ok_and(|age| age > WEEK)
        });
        if ours && old {
            // Failing is harmless: it can go next time.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Prepares once, on the calling thread.
pub fn prepare_now(project: &Project) -> Prepared {
    let never = AtomicBool::new(false);
    Workshop::default()
        .prepare(&Needs::of(project), &never)
        .expect("only stops when told to")
}

/// The background thread, always working on the newest request.
pub struct Preparer {
    /// Gone once the app closes.
    ask: Option<Sender<(Needs, Arc<AtomicBool>)>>,
    thread: Option<JoinHandle<()>>,
    done: Receiver<Prepared>,
    stop_current: Arc<AtomicBool>,
}

impl Preparer {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<(Needs, Arc<AtomicBool>)>();
        let (tell, done) = channel();
        let thread = std::thread::spawn(move || {
            tidy_cache();
            let mut workshop = Workshop::default();
            while let Ok((needs, stop)) = asked.recv() {
                if let Some(prepared) = workshop.prepare(&needs, &stop) {
                    if tell.send(prepared).is_err() {
                        return;
                    }
                    wake();
                }
            }
        });
        Self {
            ask: Some(ask),
            thread: Some(thread),
            done,
            stop_current: Arc::default(),
        }
    }

    pub fn request(&mut self, needs: Needs) {
        self.stop_current.store(true, Ordering::Relaxed);
        self.stop_current = Arc::default();
        if let Some(ask) = &self.ask {
            // The thread only ends with the app.
            let _ = ask.send((needs, self.stop_current.clone()));
        }
    }

    pub fn newest(&self) -> Option<Prepared> {
        self.done.try_iter().last()
    }
}

impl Drop for Preparer {
    /// Waits, so that no ffmpeg or half-made file outlives the app.
    fn drop(&mut self) {
        self.stop_current.store(true, Ordering::Relaxed);
        self.ask = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AmbienceLayer, Words};

    fn with_text(text: &str) -> Project {
        Project {
            words: Words {
                text: text.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn only_sound_changes_need_new_preparation() {
        let base = with_text("I am calm\nI am here");
        let same = |change: fn(&mut Project)| {
            let mut p = base.clone();
            change(&mut p);
            Needs::of(&p) == Needs::of(&base)
        };
        assert!(same(|p| p.words.depth_db = 30.0));
        assert!(same(|p| p.tones.clear()));
        assert!(same(|p| p.words.text.push_str("\n\n   ")));
        assert!(!same(|p| p.words.speed = 1.5));
        assert!(!same(|p| p.words.text.push_str("\nMore")));
        assert!(!same(|p| p.words.enabled = false));
    }

    #[test]
    fn a_missing_file_is_a_message_and_the_rest_still_works() {
        let mut p = with_text("I am calm");
        p.ambience.push(AmbienceLayer {
            kind: AmbienceKind::File("C:\\nowhere\\sea.mp3".into()),
            volume: 0.5,
        });
        let done = prepare_now(&p);
        assert_eq!(done.assets.voice.len(), 1);
        assert_eq!(done.problems.len(), 1);
        assert!(
            done.problems[0].starts_with("sea.mp3"),
            "{:?}",
            done.problems
        );
    }

    #[test]
    fn a_newer_request_stops_the_old_one() {
        let stop = AtomicBool::new(true);
        let needs = Needs::of(&with_text("one\ntwo"));
        assert!(Workshop::default().prepare(&needs, &stop).is_none());
    }
}

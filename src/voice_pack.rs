//! Getting the natural voices. They come straight from the project that makes
//! them, only when asked for, and nothing is used unless it is exactly the file
//! this app was tested with.

use crate::job::{Job, hidden};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

const SOURCE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/";
/// The program that speaks, seen from the voices folder.
pub const PROGRAM: &str = "engine-1.13.8/sherpa-onnx-offline-tts.exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    Kokoro,
    Kitten,
}

/// One file to download, and what to take out of it.
struct Archive {
    /// The folder it ends up in.
    home: &'static str,
    /// The release, and the name without its ending.
    release: &'static str,
    name: &'static str,
    bytes: u64,
    sha256: &'static str,
    /// How many outer folders to leave out.
    strip: u32,
    wanted: &'static [&'static str],
}

const ENGINE: Archive = Archive {
    home: "engine-1.13.8",
    release: "v1.13.8",
    name: "sherpa-onnx-v1.13.8-win-x64-shared-MT-Release",
    bytes: 24_805_859,
    sha256: "6dffdc715a4465b989446a6105265d2cb345e7101591a17d35534b6758f6e8df",
    strip: 2,
    wanted: &[
        "bin/sherpa-onnx-offline-tts.exe",
        "bin/onnxruntime.dll",
        "bin/onnxruntime_providers_shared.dll",
    ],
};

const KOKORO: Archive = Archive {
    home: "kokoro-1.0",
    release: "tts-models",
    name: "kokoro-int8-multi-lang-v1_0",
    bytes: 132_353_410,
    sha256: "72c347230107ef8a31098ec4d468a605244beef5f1ed00db97efa13518800653",
    strip: 1,
    wanted: &[
        "model.int8.onnx",
        "voices.bin",
        "tokens.txt",
        "lexicon-us-en.txt",
        "lexicon-gb-en.txt",
        "espeak-ng-data",
        "LICENSE",
    ],
};

const KITTEN: Archive = Archive {
    home: "kitten-0.8",
    release: "tts-models",
    name: "kitten-nano-en-v0_8-int8",
    bytes: 31_220_690,
    sha256: "6fa5be852612ce761094ba74ee6123b4fc4acfefa79bf64dc63acae4a83af2fd",
    strip: 1,
    wanted: &[
        "model.int8.onnx",
        "voices.bin",
        "tokens.txt",
        "espeak-ng-data",
        "LICENSE",
    ],
};

impl Pack {
    pub const ALL: [Self; 2] = [Self::Kokoro, Self::Kitten];

    pub fn name(self) -> &'static str {
        match self {
            Self::Kokoro => "Kokoro",
            Self::Kitten => "Kitten",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Kokoro => "The most natural. 7 voices, one of them whispers.",
            Self::Kitten => "Small and light. 6 voices.",
        }
    }

    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Kokoro => "kokoro",
            Self::Kitten => "kitten",
        }
    }

    fn archive(self) -> &'static Archive {
        match self {
            Self::Kokoro => &KOKORO,
            Self::Kitten => &KITTEN,
        }
    }

    /// Its folder inside the voices folder.
    pub(crate) fn home(self) -> &'static str {
        self.archive().home
    }

    /// What is left to download for it.
    fn missing(self, folder: &Path) -> Vec<&'static Archive> {
        [&ENGINE, self.archive()]
            .into_iter()
            .filter(|archive| !archive.is_there(folder))
            .collect()
    }

    pub fn megabytes(self) -> u64 {
        let missing = folder().map(|folder| self.missing(&folder));
        let bytes: u64 = missing.iter().flatten().map(|archive| archive.bytes).sum();
        bytes.div_ceil(1_000_000)
    }
}

/// Where the voices live. They are big and can be downloaded again, so they
/// stay on this computer and go when the app is uninstalled.
pub fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("Windows has no local data folder")?;
    Ok(PathBuf::from(base).join("Undertone").join("Voices"))
}

pub fn is_installed(pack: Pack) -> bool {
    folder().is_ok_and(|folder| pack.missing(&folder).is_empty())
}

/// Removes a voice pack, and the program too when no pack needs it any more.
pub fn remove(pack: Pack) -> Result<()> {
    remove_from(&folder()?, pack)
}

fn remove_from(folder: &Path, pack: Pack) -> Result<()> {
    let bin = Workplace::new(folder)?;
    let others = Pack::ALL
        .into_iter()
        .any(|other| other != pack && other.archive().is_there(folder));
    let engine = (!others).then_some(&ENGINE);
    for archive in [Some(pack.archive()), engine].into_iter().flatten() {
        let home = folder.join(archive.home);
        if home.exists() {
            // Moved first, so it is never half there.
            std::fs::rename(home, bin.path.join(archive.home))
                .context("The voice is busy. Try again in a moment.")?;
        }
    }
    Ok(())
}

impl Archive {
    /// Looks at every part: a virus scanner may have taken one away.
    fn is_there(&self, folder: &Path) -> bool {
        let home = folder.join(self.home);
        self.wanted
            .iter()
            .filter_map(|part| part.rsplit('/').next())
            .all(|part| home.join(part).exists())
    }

    fn url(&self) -> String {
        format!("{SOURCE}{}/{}.tar.bz2", self.release, self.name)
    }

    fn install(&self, folder: &Path, work: &Workplace, state: &State) -> Result<()> {
        let file = work.path.join(format!("{}.tar.bz2", self.home));
        self.download(&file, state)?;
        ensure!(
            sha256(&file, &state.cancel)? == self.sha256,
            "The download was damaged. Try again."
        );
        let unpacked = work.path.join(self.home);
        self.unpack(&file, &unpacked, &state.cancel)?;
        let home = folder.join(self.home);
        if home.exists() {
            // Incomplete, or it would not have been downloaded again.
            move_folder(&home, &work.path.join("old"))?;
            std::fs::remove_dir_all(work.path.join("old"))?;
        }
        move_folder(&unpacked, &home).context("Could not put the voice in its place")?;
        std::fs::remove_file(file)?;
        Ok(())
    }

    fn download(&self, file: &Path, state: &State) -> Result<()> {
        let before = state.bytes.load(Ordering::Relaxed);
        let mut command = hidden(windows_tool("curl.exe")?);
        command
            // First, so that no settings file can change anything.
            .arg("--disable")
            .args(["--fail", "--location", "--silent", "--show-error"])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--connect-timeout", "20", "--retry", "2"])
            .args(["--speed-limit", "1000", "--speed-time", "30"])
            .args(["--max-filesize", &self.bytes.to_string()])
            .arg("--output")
            .arg(file)
            .arg(self.url())
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        let job = Job::start("The download", &mut command)?;
        let done = job.watch(&state.cancel, || {
            let so_far = file.metadata().map_or(0, |info| info.len());
            state.bytes.store(before + so_far, Ordering::Relaxed);
        });
        if state.cancel.load(Ordering::Relaxed) {
            return done;
        }
        done.context("Could not download it. Check the internet connection and try again.")?;
        state.bytes.store(before + self.bytes, Ordering::Relaxed);
        Ok(())
    }

    fn unpack(&self, file: &Path, into: &Path, cancel: &AtomicBool) -> Result<()> {
        std::fs::create_dir_all(into)?;
        let mut command = hidden(windows_tool("tar.exe")?);
        command
            .arg("-xf")
            .arg(file)
            .arg("-C")
            .arg(into)
            .arg(format!("--strip-components={}", self.strip))
            .args(self.wanted.iter().map(|w| format!("{}/{w}", self.name)))
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        Job::start("Unpacking", &mut command)?.finish(cancel)
    }
}

/// A tool that comes with Windows, and only that one.
fn windows_tool(name: &str) -> Result<PathBuf> {
    let windows = std::env::var_os("SystemRoot").context("Windows was not found")?;
    let tool = PathBuf::from(windows).join("System32").join(name);
    ensure!(
        tool.is_file(),
        "This needs a newer Windows 10 or Windows 11 ({name} is missing)."
    );
    Ok(tool)
}

fn sha256(file: &Path, cancel: &AtomicBool) -> Result<String> {
    let mut file = File::open(file)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("Cancelled");
        }
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Virus scanners hold on to new files for a moment, so it tries a few times.
fn move_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    std::fs::rename(from, to)
}

/// A folder for half-done work, inside the voices folder. Only one download or
/// removal has it at a time, also when two windows are open. Goes away by itself.
struct Workplace {
    path: PathBuf,
    _lock: File,
}

impl Workplace {
    fn new(folder: &Path) -> Result<Self> {
        const FAILED: &str = "Could not make a folder for the voices";
        std::fs::create_dir_all(folder).context(FAILED)?;
        let lock = File::create(folder.join(LOCK)).context(FAILED)?;
        lock.try_lock()
            .context("The voices are being changed already. Try again in a moment.")?;
        clear_old_work(folder);
        let path = folder.join("part");
        std::fs::create_dir_all(&path).context(FAILED)?;
        Ok(Self { path, _lock: lock })
    }
}

impl Drop for Workplace {
    fn drop(&mut self) {
        // What stays behind is cleared the next time.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

const LOCK: &str = "busy.lock";

/// Clears what a crash or a power cut left behind, if there is any.
pub fn tidy() {
    if let Ok(folder) = folder()
        && folder.is_dir()
    {
        // Another window may be using it. Then there is nothing to clear.
        let _ = Workplace::new(&folder);
    }
}

/// Only for who has the lock.
fn clear_old_work(folder: &Path) {
    const HOUR: Duration = Duration::from_secs(3600);
    // Failing is harmless: it can go next time.
    let _ = std::fs::remove_dir_all(folder.join("part"));
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        // Another window may be speaking right now, which takes seconds.
        let old = entry
            .metadata()
            .and_then(|info| info.modified())
            .is_ok_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .is_ok_and(|age| age > HOUR)
            });
        if old && entry.file_name().to_string_lossy().starts_with("line-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Default)]
struct State {
    bytes: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
}

/// A download that is going on. Dropping it stops it and cleans up.
pub struct Download {
    pub pack: Pack,
    state: Arc<State>,
    result: Receiver<Result<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Download {
    pub fn start(pack: Pack, wake: impl Fn() + Send + 'static) -> Result<Self> {
        Ok(Self::start_in(folder()?, pack, wake))
    }

    pub fn start_in(folder: PathBuf, pack: Pack, wake: impl Fn() + Send + 'static) -> Self {
        let state = Arc::new(State::default());
        let (tell, result) = channel();
        let thread = std::thread::spawn({
            let state = state.clone();
            move || {
                // Nobody listens any more when the app is closing.
                let _ = tell.send(install(&folder, pack, &state));
                wake();
            }
        });
        Self {
            pack,
            state,
            result,
            thread: Some(thread),
        }
    }

    /// How much has arrived, from 0 to 1.
    pub fn progress(&self) -> f32 {
        let total = self.state.total.load(Ordering::Relaxed).max(1);
        self.state.bytes.load(Ordering::Relaxed) as f32 / total as f32
    }

    pub fn cancel(&self) {
        self.state.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.cancel.load(Ordering::Relaxed)
    }

    /// How it ended, once it has.
    pub fn result(&self) -> Option<Result<()>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!("The download stopped."))),
        }
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn install(folder: &Path, pack: Pack, state: &State) -> Result<()> {
    let work = Workplace::new(folder)?;
    let missing = pack.missing(folder);
    let total = missing.iter().map(|archive| archive.bytes).sum();
    state.total.store(total, Ordering::Relaxed);
    for archive in missing {
        archive.install(folder, &work, state)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("undertone-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_changed_file_has_another_sum() {
        let folder = test_folder("sum");
        let file = folder.join("abc");
        std::fs::write(&file, "abc").unwrap();
        let go = AtomicBool::new(false);
        assert_eq!(
            sha256(&file, &go).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::write(&file, "abd").unwrap();
        assert_ne!(sha256(&file, &go).unwrap(), KOKORO.sha256);
        assert!(sha256(&file, &AtomicBool::new(true)).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn put(archive: &Archive, folder: &Path) {
        let home = folder.join(archive.home);
        std::fs::create_dir_all(&home).unwrap();
        for part in archive.wanted {
            std::fs::write(home.join(part.rsplit('/').next().unwrap()), "x").unwrap();
        }
    }

    fn left_in(folder: &Path) -> usize {
        let all = std::fs::read_dir(folder).unwrap().flatten();
        all.filter(|entry| entry.file_name() != LOCK).count()
    }

    #[test]
    fn the_program_goes_with_the_last_pack() {
        let folder = test_folder("packs");
        for archive in [&ENGINE, &KOKORO, &KITTEN] {
            put(archive, &folder);
        }
        assert!(Pack::Kokoro.missing(&folder).is_empty());
        remove_from(&folder, Pack::Kokoro).unwrap();
        assert_eq!(Pack::Kokoro.missing(&folder).len(), 1);
        assert!(Pack::Kitten.missing(&folder).is_empty());
        remove_from(&folder, Pack::Kitten).unwrap();
        assert_eq!(left_in(&folder), 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_is_removed_while_something_is_downloading() {
        let folder = test_folder("busy");
        for archive in [&ENGINE, &KOKORO] {
            put(archive, &folder);
        }
        let download = Workplace::new(&folder).unwrap();
        std::fs::write(download.path.join("half"), "x").unwrap();
        assert!(remove_from(&folder, Pack::Kokoro).is_err());
        assert!(download.path.join("half").is_file());
        assert!(Pack::Kokoro.missing(&folder).is_empty());
        drop(download);
        remove_from(&folder, Pack::Kokoro).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_pack_with_a_lost_part_counts_as_missing() {
        let folder = test_folder("lost");
        for archive in [&ENGINE, &KITTEN] {
            put(archive, &folder);
        }
        std::fs::remove_file(folder.join(PROGRAM)).unwrap();
        assert_eq!(Pack::Kitten.missing(&folder).len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let folder = test_folder("cancel");
        let state = State::default();
        state.cancel.store(true, Ordering::Relaxed);
        assert!(install(&folder, Pack::Kitten, &state).is_err());
        assert_eq!(left_in(&folder), 0);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_program_is_where_it_is_unpacked() {
        let (home, name) = PROGRAM.split_once('/').unwrap();
        assert_eq!(home, ENGINE.home);
        assert!(ENGINE.wanted.contains(&format!("bin/{name}").as_str()));
    }
}

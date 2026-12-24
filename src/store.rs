//! Saving and opening projects, and remembering the last session.

use crate::model::Project;
use anyhow::{Context, Result, ensure};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const EXTENSION: &str = "undertone";
const LARGEST: u64 = 4 << 20;
const NOT_OURS: &str = "That is not an Undertone project.";

fn read(path: &Path) -> Result<Project> {
    let size = std::fs::metadata(path)
        .with_context(|| format!("Could not open {}", path.display()))?
        .len();
    ensure!(size <= LARGEST, "That file is too big to be a project.");
    let text = std::fs::read_to_string(path).context(NOT_OURS)?;
    // A bare list would otherwise count as a project full of defaults.
    ensure!(text.trim_start().starts_with('{'), NOT_OURS);
    let project: Project = serde_json::from_str(&text).context(NOT_OURS)?;
    Ok(project.sanitized())
}

/// Opens a project file, which may come from a stranger. The second value says
/// whether files on other computers were left out: only looking at one of those
/// would already send them this person's Windows sign-in.
pub fn open(path: &Path) -> Result<(Project, bool)> {
    // Any settings file would "open" too, and Save would then destroy it.
    let ours = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    ensure!(ours, NOT_OURS);
    let project = read(path)?;
    let safe = project.with_local_files_only();
    let left_out = safe != project;
    Ok((safe, left_out))
}

/// The work from last time. A damaged file is set aside, not overwritten.
pub fn open_session(path: &Path) -> Option<Project> {
    match read(path) {
        Ok(project) => Some(project),
        Err(_) => {
            // Fails when there is none yet, which is fine.
            let _ = std::fs::rename(path, path.with_extension("damaged"));
            None
        }
    }
}

pub fn save(path: &Path, project: &Project) -> Result<()> {
    let text = serde_json::to_string_pretty(project)?;
    ensure!(
        text.len() as u64 <= LARGEST,
        "This project has too much text to save."
    );
    replace(path, &text).with_context(|| format!("Could not save {}", path.display()))
}

/// Writes beside the target first, so a crash cannot ruin the saved copy.
pub fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let part = path.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, path))
        .inspect_err(|_| drop(std::fs::remove_file(&part)))
}

fn app_folder() -> Result<PathBuf> {
    let base = std::env::var_os("APPDATA").context("Windows has no app data folder")?;
    let folder = PathBuf::from(base).join("Undertone");
    std::fs::create_dir_all(&folder).context("Could not make the app's folder")?;
    Ok(folder)
}

/// Where the app's own settings are kept.
pub fn settings_path() -> Option<PathBuf> {
    Some(app_folder().ok()?.join("settings.json"))
}

/// Where the person's own themes and presets are kept.
pub fn presets_path() -> Option<PathBuf> {
    Some(app_folder().ok()?.join("presets.json"))
}

/// The right to keep work in progress between runs. One window has it at a time.
pub struct Claim {
    pub path: PathBuf,
    _lock: File,
}

/// `None` when another window has it, or the folder cannot be used.
pub fn claim_session() -> Option<Claim> {
    claim_in(&app_folder().ok()?)
}

fn claim_in(folder: &Path) -> Option<Claim> {
    let lock = File::create(folder.join("session.lock")).ok()?;
    lock.try_lock().ok()?;
    Some(Claim {
        path: folder.join("last-session.undertone"),
        _lock: lock,
    })
}

/// A new file for a voice recording.
pub fn recording_path() -> Result<PathBuf> {
    let folder = app_folder()?.join("Recordings");
    std::fs::create_dir_all(&folder).context("Could not make the recordings folder")?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    Ok(folder.join(format!("My voice {stamp}.wav")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("undertone-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_saved_project_opens_the_same() {
        let path = file("save.undertone");
        for (_, _, project) in crate::model::templates() {
            save(&path, &project).unwrap();
            assert_eq!(open(&path).unwrap(), (project, false));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn damaged_files_give_a_message() {
        let path = file("bad.undertone");
        for content in [&b"{ not json"[..], &[0xff, 0xfe, 0x00], b"[]", b""] {
            std::fs::write(&path, content).unwrap();
            assert!(open(&path).is_err());
        }
        assert!(open_session(&path).is_none());
        let aside = path.with_extension("damaged");
        assert!(aside.is_file(), "a damaged session is kept");
        std::fs::remove_file(aside).unwrap();
        assert!(open(&path).is_err());
        assert!(open_session(&path).is_none());
    }

    #[test]
    fn only_one_window_keeps_the_session() {
        let folder = file("claims");
        std::fs::create_dir_all(&folder).unwrap();
        let first = claim_in(&folder).expect("nobody has it yet");
        assert!(claim_in(&folder).is_none());
        drop(first);
        assert!(claim_in(&folder).is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn other_json_files_are_not_projects() {
        let path = file("settings.json");
        std::fs::write(&path, "{}").unwrap();
        assert!(open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn files_on_other_computers_are_left_out() {
        use crate::model::{AmbienceKind, AmbienceLayer, Backdrop, VoiceSource};
        let path = file("network.undertone");
        for far in [
            r"\\evil\share\a.png",
            r"\\?\UNC\evil\s\a.png",
            r"\\.\pipe\a",
            "//evil/s/a.png",
            "a.png",
        ] {
            let mut project = Project::default();
            project.picture.backdrop = Backdrop::Image(far.into());
            project.words.source = VoiceSource::File(far.into());
            let kinds = [far, r"C:\sounds\mine.mp3"].map(|p| AmbienceKind::File(p.into()));
            project.ambience = kinds.map(|kind| AmbienceLayer { kind, volume: 0.5 }).into();
            project.picture.photos = vec![far.into(), r"C:\photos\me.jpg".into()];
            save(&path, &project).unwrap();
            let (opened, left_out) = open(&path).unwrap();
            assert_eq!(opened.picture.photos.len(), 1, "{far}");
            assert!(left_out, "{far}");
            assert_eq!(opened.ambience.len(), 1, "{far}");
            assert_eq!(opened.words.source, VoiceSource::Spoken);
            assert_eq!(opened.picture.backdrop, Backdrop::Drift);
        }
        std::fs::remove_file(path).unwrap();
    }
}

//! What happens after a click: file windows, recording, exporting.

use super::closing::Leaving;
use super::{Action, App};
use crate::audio::recorder::Recorder;
use crate::export::Running;
use crate::model::{AmbienceKind, AmbienceLayer, Backdrop, MAX_LAYERS, Project, VoiceSource};
use crate::practices::all_starts;
use crate::store;
use eframe::egui::{Context, Ui};
use rfd::FileDialog;
use std::path::{Path, PathBuf};

const SOUNDS: &[&str] = &["mp3", "wav", "m4a", "flac", "ogg", "opus", "aac", "wma"];
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
const FILMS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];

fn is_one_of(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .is_some_and(|e| list.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

impl App {
    pub(super) fn act(&mut self, action: Action, ctx: &Context, frame: &eframe::Frame) {
        if matches!(
            action,
            Action::New(_) | Action::NewFromOwn(_) | Action::Open
        ) && self.recorder.is_some()
        {
            self.say("Stop the recording first.", true);
            return;
        }
        let dialog = FileDialog::new().set_parent(frame);
        match action {
            Action::New(name) => {
                if let Some((_, _, project)) = all_starts().find(|start| start.0 == name) {
                    self.leave_for(Leaving::New(Box::new(project)), ctx);
                }
            }
            Action::NewFromOwn(i) => {
                if let Some(start) = self.presets.starts.get(i) {
                    self.leave_for(Leaving::New(Box::new(start.project.clone())), ctx);
                }
            }
            Action::Open => {
                let picked = dialog
                    .add_filter("Undertone project", &[store::EXTENSION])
                    .pick_file();
                if let Some(path) = picked {
                    self.leave_for(Leaving::Open(path), ctx);
                }
            }
            Action::Save => self.save_project(dialog),
            Action::SaveAndLeave => {
                self.save_project(dialog);
                self.leave_if_saved(ctx);
            }
            Action::PickSound => {
                let all: Vec<_> = SOUNDS.iter().chain(FILMS).copied().collect();
                if let Some(path) = dialog.add_filter("Sound", &all).pick_file() {
                    self.add_sound(path);
                }
            }
            Action::PickVoice => {
                if let Some(path) = dialog.add_filter("Sound", SOUNDS).pick_file() {
                    self.project.words.source = VoiceSource::File(path);
                }
            }
            Action::PickBackdrop => {
                let all: Vec<_> = PICTURES.iter().chain(FILMS).copied().collect();
                if let Some(path) = dialog.add_filter("Picture or video", &all).pick_file() {
                    self.set_backdrop(path);
                }
            }
            Action::PickPhotos => {
                let picked = dialog.add_filter("Photos", PICTURES).pick_files();
                self.add_photos(picked.unwrap_or_default());
            }
            Action::Record => self.start_recording(ctx),
            Action::Export => self.start_export(dialog, ctx),
        }
    }

    pub(super) fn start_from(&mut self, project: Project) {
        self.switch_to(project, None);
        let text = "Started a new project. Ctrl+Z brings the old one back.";
        self.say(text, false);
    }

    /// Opens the file that a window was started for.
    pub fn start_with(&mut self, path: &Path) {
        self.open_project(path);
        self.forget_history();
    }

    pub fn open_project(&mut self, path: &Path) {
        match store::open(path) {
            Ok((project, left_out)) => {
                self.switch_to(project, Some(path.to_owned()));
                self.notice = None;
                if left_out {
                    let text = "Files from other computers were left out. Add them again if you \
                                trust them.";
                    self.say(text, true);
                }
            }
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }

    pub(super) fn save_project(&mut self, dialog: FileDialog) {
        let path = self.file.clone().or_else(|| {
            dialog
                .add_filter("Undertone project", &[store::EXTENSION])
                .set_file_name(format!("{}.{}", self.project.file_stem(), store::EXTENSION))
                .save_file()
        });
        let Some(path) = path else { return };
        match store::save(&path, &self.project) {
            Ok(()) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.say(format!("Saved {name}"), false);
                self.file = Some(path);
                self.saved = Some(self.project.clone());
            }
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }

    fn add_sound(&mut self, path: PathBuf) {
        let kind = AmbienceKind::File(path);
        let layers = self.shown_ambience();
        if layers.iter().any(|layer| layer.kind == kind) {
            return;
        }
        if layers.len() >= MAX_LAYERS {
            self.say(
                "That is the most sounds at once. Switch one off first.",
                true,
            );
            return;
        }
        layers.push(AmbienceLayer { kind, volume: 0.6 });
    }

    fn set_backdrop(&mut self, path: PathBuf) {
        self.project.picture.backdrop = if is_one_of(&path, FILMS) {
            Backdrop::Video(path)
        } else {
            Backdrop::Image(path)
        };
    }

    /// Files dropped on the window go where they belong.
    pub(super) fn take_dropped_files(&mut self, ui: &Ui) {
        let dropped = ui.input(|i| i.raw.dropped_files.clone());
        let dropped: Vec<PathBuf> = dropped.iter().map(|file| file.path().to_owned()).collect();
        let is_photo = |path: &PathBuf| is_one_of(path, PICTURES);
        // Several pictures at once, or more for a movie that is being made.
        let making_movie = self.project.picture.backdrop == Backdrop::Photos;
        let for_movie = making_movie || dropped.iter().filter(|path| is_photo(path)).count() > 1;
        let (photos, others): (Vec<_>, Vec<_>) = dropped
            .into_iter()
            .partition(|path| for_movie && is_photo(path));
        if !photos.is_empty() {
            self.add_photos(photos);
            self.tab = super::Tab::Picture;
        }
        for path in others {
            if is_one_of(&path, SOUNDS) {
                self.add_sound(path);
                self.tab = super::Tab::Sound;
            } else if is_one_of(&path, PICTURES) || is_one_of(&path, FILMS) {
                self.set_backdrop(path);
                self.tab = super::Tab::Picture;
            } else if is_one_of(&path, &[store::EXTENSION]) && self.recorder.is_none() {
                self.leave_for(Leaving::Open(path), ui.ctx());
            } else {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.say(format!("{name} is not a sound, picture or video."), true);
            }
        }
    }

    fn start_recording(&mut self, ctx: &Context) {
        // Otherwise the microphone would pick up the speakers.
        self.player.stop();
        match store::recording_path() {
            Ok(path) => {
                let ctx = ctx.clone();
                self.recorder = Some(Recorder::start(path, move || ctx.request_repaint()));
            }
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }

    pub(super) fn collect_recording(&mut self) {
        let Some(result) = self.recorder.as_mut().and_then(Recorder::result) else {
            return;
        };
        self.recorder = None;
        match result {
            Ok(path) => {
                self.project.words.source = VoiceSource::File(path);
                self.say("Your recording is in. Press play to hear the mix.", false);
            }
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }

    fn start_export(&mut self, dialog: FileDialog, ctx: &Context) {
        let extension = self.project.format.extension();
        let picked = dialog
            .add_filter(self.project.format.label(), &[extension])
            .set_file_name(format!("{}.{extension}", self.project.file_stem()))
            .save_file();
        let Some(target) = picked else { return };
        let target = if is_one_of(&target, &[extension]) {
            target
        } else {
            // Keep dots in the name: "Sleep 1.5" must not become "Sleep 1.mp4".
            let mut name = target.into_os_string();
            name.push(format!(".{extension}"));
            let named = PathBuf::from(name);
            if named.exists() {
                // The save window asked about the name without the ending.
                self.say(
                    format!("{} already exists. Choose another name.", named.display()),
                    true,
                );
                return;
            }
            named
        };
        self.player.stop();
        let ctx = ctx.clone();
        self.running = Some(Running::start(
            self.project.clone(),
            self.assets.clone(),
            target,
            move || ctx.request_repaint(),
        ));
    }

    pub(super) fn collect_export(&mut self) {
        let Some(running) = &mut self.running else {
            return;
        };
        let Some(result) = running.result() else {
            return;
        };
        let (target, cancelled) = (running.target.clone(), running.is_cancelled());
        self.running = None;
        self.show_export = false;
        match result {
            Ok(()) => {
                let name = target.file_name().unwrap_or_default().to_string_lossy();
                self.say(format!("Saved {name}"), false);
                if let Some(notice) = &mut self.notice {
                    notice.file = Some(target);
                }
            }
            Err(_) if cancelled => self.say("Export cancelled.", false),
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }
}

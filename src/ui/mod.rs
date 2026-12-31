//! The window.

mod actions;
mod closing;
mod depth;
mod export_dialog;
mod history;
mod journey;
mod photos;
mod picture;
mod presets;
mod preview;
mod sleep;
mod sound;
mod stage;
#[cfg(test)]
mod tests;
mod text_box;
mod theme;
mod veil;
mod voices;
mod widgets;
mod words;

use crate::audio::{player::Player, recorder::Recorder};
use crate::dsp::mixer::{Assets, Levels};
use crate::export::Running;
use crate::model::Project;
#[cfg(test)]
use crate::model::templates;
use crate::practices::all_starts;
use crate::prepare::{Needs, Preparer};
use crate::presets::Presets;
use crate::settings::Settings;
use crate::speech::{self, Voice};
use crate::store;
use crate::voice_pack::Download;
use closing::Leaving;
use eframe::egui::{
    self, Align, CentralPanel, Color32, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers,
    Panel, RichText, ScrollArea, Stroke, TextEdit, TextureHandle, Ui, vec2,
};
use history::History;
use photos::Thumbs;
use presets::Asking;
use preview::{Look, Preview};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use theme::*;
use veil::Veil;

/// Wait for a pause in typing before speaking the lines again.
const SETTLE: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Sound,
    Words,
    Picture,
}

/// Things that need the window itself, done after the frame is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// From the ready-made one with this name.
    New(&'static str),
    NewFromOwn(usize),
    Open,
    Save,
    PickSound,
    PickVoice,
    PickBackdrop,
    PickPhotos,
    Record,
    Export,
    SaveAndLeave,
}

struct Notice {
    text: String,
    is_problem: bool,
    /// Stays until it is dismissed, instead of going away by itself.
    stays: bool,
    file: Option<PathBuf>,
    since: Instant,
}

pub struct App {
    project: Project,
    /// The project as of the last frame, to notice changes.
    seen: Project,
    /// The project before the change being made right now.
    before_change: Option<Project>,
    changed_at: Option<Instant>,
    history: History,
    session: Option<PathBuf>,
    /// The project as it was last opened or saved, if that is known.
    saved: Option<Project>,
    /// What waits for an answer to the question about unsaved changes.
    leaving: Option<Leaving>,
    may_close: bool,
    file: Option<PathBuf>,
    settings: Settings,
    /// Where the settings are kept, if anywhere.
    settings_file: Option<PathBuf>,
    presets: Presets,
    presets_file: Option<PathBuf>,
    /// The question about one of the person's own presets.
    asking: Option<Asking>,

    tab: Tab,
    action: Option<Action>,
    notice: Option<Notice>,
    show_export: bool,
    show_voices: bool,
    /// Natural voices on their way.
    getting_voice: Option<Download>,
    /// The project that asked for a voice is still open, so it may use it.
    use_new_voice: bool,
    own_voice: bool,
    solo_voice: bool,
    /// The Sound tab shows the end of the sound journey.
    at_journey_end: bool,

    player: Player,
    levels: VecDeque<Levels>,
    levels_at: Option<Instant>,
    recorder: Option<Recorder>,
    running: Option<Running>,

    voices: Vec<Voice>,
    voices_coming: Receiver<Vec<Voice>>,
    preparer: Preparer,
    prepared_for: Option<Needs>,
    asked_for: Option<Needs>,
    preparing: bool,
    /// Some sound or voice could not be prepared.
    incomplete: bool,
    assets: Assets,

    preview: Preview,
    texture: Option<TextureHandle>,
    drawn: Option<(Look, u32)>,
    picture_problem: Option<String>,
    thumbs: Thumbs,
    /// The picture lies over the whole screen.
    veil: Option<Veil>,
}

impl App {
    /// `session` is where work in progress is kept, if anywhere.
    pub fn new(ctx: &egui::Context, project: Project, session: Option<PathBuf>) -> Self {
        theme::apply(ctx);
        let wake = |ctx: &egui::Context| {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let (tell, voices_coming) = channel();
        let woken = wake(ctx);
        std::thread::spawn(move || {
            // Without a list the default voice still works.
            let _ = tell.send(speech::voices().unwrap_or_default());
            woken();
        });
        // Work brought back from last time may never have been saved to a file.
        let untouched =
            project == Project::default() || all_starts().any(|(_, _, start)| start == project);
        let saved = (session.is_none() || untouched).then(|| project.clone());
        Self {
            player: Player::new(&project),
            seen: project.clone(),
            saved,
            leaving: None,
            may_close: false,
            project,
            before_change: None,
            changed_at: None,
            history: History::default(),
            session,
            file: None,
            settings: Settings::default(),
            settings_file: None,
            presets: Presets::default(),
            presets_file: None,
            asking: None,
            tab: Tab::Sound,
            action: None,
            notice: None,
            show_export: false,
            show_voices: false,
            getting_voice: None,
            use_new_voice: false,
            own_voice: false,
            solo_voice: false,
            at_journey_end: false,
            levels: VecDeque::with_capacity(depth::HISTORY),
            levels_at: None,
            recorder: None,
            running: None,
            voices: Vec::new(),
            voices_coming,
            preparer: Preparer::new(wake(ctx)),
            prepared_for: None,
            asked_for: None,
            preparing: true,
            incomplete: false,
            assets: Assets::default(),
            preview: Preview::new(wake(ctx)),
            texture: None,
            drawn: None,
            picture_problem: None,
            thumbs: Thumbs::new(wake(ctx)),
            veil: None,
        }
    }

    /// Uses the settings kept in `file`, and keeps them there from now on.
    pub fn remember_settings_in(&mut self, file: PathBuf, ctx: &egui::Context) {
        self.settings = Settings::load(&file);
        self.settings_file = Some(file);
        if self.settings.night {
            self.show_look(ctx);
        }
    }

    fn show_look(&self, ctx: &egui::Context) {
        theme::set_night(ctx, self.settings.night);
        let bar = if self.settings.night {
            egui::SystemTheme::Dark
        } else {
            egui::SystemTheme::Light
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(bar));
    }

    fn change_settings(&mut self, settings: Settings, ctx: &egui::Context) {
        if settings == self.settings {
            return;
        }
        self.settings = settings;
        self.show_look(ctx);
        let kept = self.settings_file.as_ref().map(|file| settings.save(file));
        if let Some(Err(error)) = kept {
            self.say(format!("{error:#}"), true);
        }
    }

    /// Goes dark for the night when a sleep timer is about to run.
    fn dim_for_sleep(&mut self, ctx: &egui::Context) {
        if self.settings.night_with_sleep && self.player.sleep_length().is_some() {
            let night = Settings {
                night: true,
                ..self.settings
            };
            self.change_settings(night, ctx);
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new("Undertone")
                    .font(display(23.0))
                    .color(colors().ink),
            );
            ui.add_space(14.0);
            let name = TextEdit::singleline(&mut self.project.name)
                .hint_text("Name this one")
                .char_limit(80)
                .desired_width(210.0)
                .margin(vec2(8.0, 6.0));
            text_box::text_box(ui, name);
            self.new_from_menu(ui);
            if ui.button("Open…").clicked() {
                self.action = Some(Action::Open);
            }
            if ui.button("Save").clicked() {
                self.action = Some(Action::Save);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let export = widgets::strong_button("Export…").min_size(vec2(104.0, 36.0));
                if ui.add(export).clicked() {
                    self.open_export();
                }
                if widgets::night_button(ui, self.settings.night).clicked() {
                    let other = Settings {
                        night: !self.settings.night,
                        ..self.settings
                    };
                    self.change_settings(other, ui.ctx());
                }
            });
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (tab, name) in [
                (Tab::Sound, "Sound"),
                (Tab::Words, "Words"),
                (Tab::Picture, "Picture"),
            ] {
                let on = self.tab == tab;
                let color = if on { colors().ink } else { colors().soft };
                let text = RichText::new(name).font(display(19.0)).color(color);
                let button = egui::Button::selectable(on, text)
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE);
                let response = ui
                    .scope(|ui| {
                        ui.spacing_mut().button_padding = vec2(0.0, 5.0);
                        ui.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
                        ui.add(button)
                    })
                    .inner;
                if on || response.hovered() || response.has_focus() {
                    let color = if on { colors().ink } else { colors().sea_pale };
                    let y = response.rect.bottom() + 1.0;
                    ui.painter()
                        .hline(response.rect.x_range(), y, Stroke::new(3.0, color));
                }
                if response.clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.add_space(8.0);
    }

    fn shortcuts(&mut self, ui: &Ui) {
        if self.asking.is_some() {
            return;
        }
        let typing = ui.ctx().text_edit_focused();
        let pressed = |modifiers, key| {
            ui.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
        };
        if pressed(Modifiers::COMMAND, Key::S) {
            self.action = Some(Action::Save);
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            self.action = Some(Action::Open);
        }
        if pressed(Modifiers::COMMAND, Key::E) {
            self.open_export();
        }
        if typing || self.show_export || self.show_voices || self.leaving.is_some() {
            return;
        }
        // A focused button already reacts to Space by itself.
        let button_focused = ui.memory(|m| m.focused().is_some());
        if !button_focused && pressed(Modifiers::NONE, Key::Space) {
            self.toggle_play(ui.ctx());
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.redo();
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
    }

    fn push_to_player(&self) {
        self.player
            .set(&self.project, &self.assets, self.solo_voice);
    }

    fn toggle_play(&mut self, ctx: &egui::Context) {
        if self.player.is_playing() {
            self.player.stop();
        } else if self.recorder.is_some() {
            // The microphone would pick up the speakers.
            self.say("Stop the recording first.", true);
        } else {
            self.retry_preparing();
            if self.notice.as_ref().is_some_and(|n| !n.is_problem) {
                self.notice = None;
            }
            self.levels.clear();
            // It starts at the start, so show the start.
            self.at_journey_end = false;
            self.push_to_player();
            self.player.play();
            self.dim_for_sleep(ctx);
        }
    }

    fn open_export(&mut self) {
        self.show_export = true;
        self.retry_preparing();
    }

    fn say(&mut self, text: impl Into<String>, is_problem: bool) {
        self.notice = Some(Notice {
            text: text.into(),
            is_problem,
            stays: is_problem,
            file: None,
            since: Instant::now(),
        });
    }

    fn notice_changes(&mut self) {
        self.register_edit();
        let settled = self.changed_at.is_some_and(|t| t.elapsed() >= SETTLE);
        if settled {
            self.changed_at = None;
            self.close_change();
            if let Err(error) = self.keep_session() {
                self.say(format!("{error:#}"), true);
            }
        }
        let needs = Needs::of(&self.project);
        self.preparing = self.prepared_for.as_ref() != Some(&needs);
        let first = self.asked_for.is_none();
        if self.preparing
            && self.asked_for.as_ref() != Some(&needs)
            && (settled || first || self.changed_at.is_none())
        {
            self.preparer.request(needs.clone());
            self.asked_for = Some(needs);
        }
    }

    /// Something missing before may be there now, like a just installed ffmpeg.
    fn retry_preparing(&mut self) {
        if self.incomplete {
            self.incomplete = false;
            self.prepared_for = None;
            self.asked_for = None;
        }
    }

    fn keep_session(&self) -> anyhow::Result<()> {
        match &self.session {
            Some(path) => store::save(path, &self.project),
            None => Ok(()),
        }
    }

    /// Picks up whatever the background threads have finished.
    fn collect(&mut self) {
        if let Ok(voices) = self.voices_coming.try_recv() {
            self.voices = voices;
        }
        if let Some(done) = self.preparer.newest() {
            self.assets = done.assets;
            self.prepared_for = Some(done.needs);
            self.incomplete = !done.problems.is_empty();
            if let Some(problem) = done.problems.into_iter().next() {
                self.say(problem, true);
            }
            self.push_to_player();
        }
        if let Some(problem) = self.player.take_problem() {
            self.say(problem, true);
        }
        if self.player.take_fell_asleep() {
            self.say("The sleep timer stopped the sound.", false);
            // It is read in the morning, not in the next few seconds.
            if let Some(notice) = &mut self.notice {
                notice.stays = true;
            }
        }
        self.collect_recording();
        self.collect_voice();
        self.collect_export();
        let old = |n: &Notice| !n.stays && n.since.elapsed() > Duration::from_secs(20);
        if self.notice.as_ref().is_some_and(old) {
            self.notice = None;
        }
    }

    /// Only redraw as often as something on screen is really changing.
    fn plan_next_frame(&mut self, ui: &Ui, was_playing: bool) {
        // One more frame after the sound ends by itself, to show that it did.
        if was_playing || self.player.is_playing() {
            // By the clock, so the waves move equally fast however often we draw.
            const STEP: Duration = Duration::from_millis(30);
            if self.levels_at.is_none_or(|at| at.elapsed() >= STEP) {
                self.levels_at = Some(Instant::now());
                if self.levels.len() == depth::HISTORY {
                    self.levels.pop_front();
                }
                self.levels.push_back(self.player.levels());
            }
            // A color that pulses needs every single frame to look right.
            let pulses = self.project.picture.color_hz.is_some();
            let wait = if pulses { 12 } else { 33 };
            ui.ctx().request_repaint_after(Duration::from_millis(wait));
        } else if self.recorder.is_some() || self.running.is_some() || self.getting_voice.is_some()
        {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        } else if self.changed_at.is_some() {
            ui.ctx().request_repaint_after(SETTLE);
        } else if self.preparing {
            // The number of lines that are ready goes up.
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
    }
}

fn show_in_folder(file: &Path) {
    let mut argument = std::ffi::OsString::from("/select,");
    argument.push(file);
    // If Explorer will not open, the message already names the file.
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let explorer = PathBuf::from(windows).join("explorer.exe");
    let _ = std::process::Command::new(explorer).arg(argument).spawn();
}

impl eframe::App for App {
    /// Also runs while the window is minimized, when `ui` does not.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.hold_close(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let was_playing = self.player.is_playing();
        self.collect();
        self.shortcuts(ui);
        self.take_dropped_files(ui);
        Panel::top("header")
            .exact_size(60.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(colors().mist)
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(ui, |ui| self.header(ui));
        Panel::left("controls")
            .exact_size(392.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(colors().mist).inner_margin(Margin {
                left: 18,
                right: 4,
                top: 2,
                bottom: 0,
            }))
            .show(ui, |ui| {
                self.tabs(ui);
                self.recording_controls(ui);
                ScrollArea::vertical()
                    .id_salt(self.tab as u8)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 12.0);
                        match self.tab {
                            Tab::Sound => self.sound_tab(ui),
                            Tab::Words => self.words_tab(ui),
                            Tab::Picture => self.picture_tab(ui),
                        }
                        ui.add_space(18.0);
                    });
            });
        Panel::bottom("depth")
            .exact_size(232.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(colors().mist).inner_margin(Margin {
                left: 12,
                right: 18,
                top: 8,
                bottom: 18,
            }))
            .show(ui, |ui| self.depth_panel(ui));
        CentralPanel::default()
            .frame(Frame::new().fill(colors().mist).inner_margin(Margin {
                left: 12,
                right: 18,
                top: 2,
                bottom: 0,
            }))
            .show(ui, |ui| self.stage(ui));
        self.export_window(ui);
        self.voices_window(ui);
        self.preset_window(ui);
        self.ask_before_leaving(ui);
        if let Some(action) = self.action.take() {
            self.act(action, ui.ctx(), frame);
        }
        self.notice_changes();
        self.look_after_veil();
        self.plan_next_frame(ui, was_playing);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Nowhere left to show a message; the last autosave is still there.
        let _ = self.keep_session();
    }
}

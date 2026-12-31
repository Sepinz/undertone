//! Keeping, using and removing the person's own word themes and presets.

use super::text_box::text_box;
use super::theme::*;
use super::widgets::strong_button;
use super::{Action, App};
use crate::model::{Start, templates};
use crate::phrases::{self, THEMES};
use crate::practices::{chakras, practices};
use crate::presets::{self, Kind, MAX_NAME_CHARS, Presets};
use anyhow::Context as _;
use eframe::egui::{
    Align, Button, Frame, Id, Key, Layout, Modal, RichText, ScrollArea, TextEdit, Ui, vec2,
};
use std::path::PathBuf;

/// The question on screen about one of the person's own presets.
pub(super) enum Asking {
    /// What to call the new one.
    Name(Kind, String),
    /// Whether to remove the one with this name.
    Remove(Kind, String),
}

/// What was clicked in a list of the person's own presets.
enum Picked {
    Use(usize),
    Remove(String),
}

/// Lists the person's own presets above the ready-made ones, if there are any.
fn own_list<'a>(ui: &mut Ui, names: impl Iterator<Item = &'a str>) -> Option<Picked> {
    let mut picked = None;
    let mut names = names.enumerate().peekable();
    names.peek()?;
    ui.label(soft("Your own"));
    for (i, name) in names {
        ui.horizontal(|ui| {
            // The empty text on the right keeps the name on the left.
            if ui
                .add(Button::new(name).right_text("").min_size(vec2(150.0, 0.0)))
                .clicked()
            {
                picked = Some(Picked::Use(i));
            }
            let remove = ui.button("×").on_hover_text(format!("Remove {name}"));
            if remove.clicked() {
                picked = Some(Picked::Remove(name.to_owned()));
            }
        });
    }
    ui.separator();
    picked
}

/// A menu whose list scrolls when the window has no room for all of it. What
/// `last` adds is always in sight.
fn long_menu(
    ui: &mut Ui,
    name: &str,
    app: &mut App,
    list: impl FnOnce(&mut App, &mut Ui),
    last: impl FnOnce(&mut App, &mut Ui),
) {
    const LAST_HEIGHT: f32 = 76.0;
    let window = ui.ctx().content_rect();
    let button = ui.cursor();
    ui.menu_button(name, |ui| {
        let below = window.bottom() - button.top() - 36.0;
        // The menu opens upwards when there is more room there.
        let room = below.max(button.top() - window.top()) - LAST_HEIGHT;
        ScrollArea::vertical()
            .max_height(room)
            .show(ui, |ui| list(app, ui));
        ui.separator();
        last(app, ui);
    });
}

impl App {
    /// Keeps the person's own presets in `file` from now on.
    pub fn remember_presets_in(&mut self, file: PathBuf) {
        match Presets::load(&file) {
            Ok(presets) => self.presets = presets,
            Err(error) => self.say(format!("{error:#}"), true),
        }
        self.presets_file = Some(file);
    }

    pub(super) fn new_from_menu(&mut self, ui: &mut Ui) {
        long_menu(ui, "New from…", self, Self::start_choices, |app, ui| {
            let hint = "Keeps the sound, words and picture you have now, to start from again";
            let save = ui.button("Save this as a preset…").on_hover_text(hint);
            if save.clicked() {
                let name = app.project.name.clone();
                app.ask(Asking::Name(Kind::Start, name));
                ui.close();
            }
        });
    }

    fn start_choices(&mut self, ui: &mut Ui) {
        match own_list(ui, self.presets.starts.iter().map(|s| s.name.as_str())) {
            Some(Picked::Use(i)) => {
                self.action = Some(Action::NewFromOwn(i));
                ui.close();
            }
            Some(Picked::Remove(name)) => {
                self.ask(Asking::Remove(Kind::Start, name));
                ui.close();
            }
            None => {}
        }
        self.starts(ui, &templates());
        ui.separator();
        ui.label(soft("From the guide"));
        self.starts(ui, &practices());
        ui.menu_button("One chakra", |ui| self.starts(ui, &chakras()));
    }

    fn starts(&mut self, ui: &mut Ui, starts: &[Start]) {
        for (name, about, _) in starts {
            if ui.button(*name).on_hover_text(*about).clicked() {
                self.action = Some(Action::New(name));
                ui.close();
            }
        }
    }

    pub(super) fn ready_made_menu(&mut self, ui: &mut Ui) {
        long_menu(ui, "Ready-made…", self, Self::theme_choices, |app, ui| {
            let some = !app.project.words.lines().is_empty();
            let save = ui.add_enabled(some, Button::new("Save my sentences…"));
            let hint = "Write some sentences first";
            if save.on_disabled_hover_text(hint).clicked() {
                app.ask(Asking::Name(Kind::Theme, String::new()));
                ui.close();
            }
        });
    }

    fn theme_choices(&mut self, ui: &mut Ui) {
        ui.label(soft("Adds sentences you can change"));
        match own_list(ui, self.presets.themes.iter().map(|t| t.name.as_str())) {
            Some(Picked::Use(i)) => {
                if let Some(theme) = self.presets.themes.get(i) {
                    let words = &mut self.project.words;
                    words.text = phrases::add_to(&words.text, theme.text.lines());
                }
                ui.close();
            }
            Some(Picked::Remove(name)) => {
                self.ask(Asking::Remove(Kind::Theme, name));
                ui.close();
            }
            None => {}
        }
        for theme in THEMES {
            let button = ui.button(theme.name).on_hover_text(theme.lines.join("\n"));
            if button.clicked() {
                let words = &mut self.project.words;
                words.text = phrases::add_to(&words.text, theme.lines.iter().copied());
                ui.close();
            }
        }
    }

    fn ask(&mut self, asking: Asking) {
        // Another window may have changed them since.
        if let Some(file) = self.presets_file.take() {
            self.remember_presets_in(file);
        }
        self.asking = Some(asking);
    }

    pub(super) fn preset_window(&mut self, ui: &mut Ui) {
        // Taken out while it is shown, and put back unless it was answered.
        let Some(asking) = self.asking.take() else {
            return;
        };
        let response = Modal::new(Id::unique("preset"))
            .frame(Frame::popup(&ui.ctx().global_style()).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(340.0);
                match asking {
                    Asking::Name(kind, name) => self.ask_name(ui, kind, name),
                    Asking::Remove(kind, name) => self.ask_remove(ui, kind, name),
                }
            });
        if !response.should_close() {
            self.asking = response.inner;
        }
    }

    /// Gives the question back while it has no answer.
    fn ask_name(&mut self, ui: &mut Ui, kind: Kind, mut name: String) -> Option<Asking> {
        let (title, about) = match kind {
            Kind::Theme => (
                "Save your sentences",
                "You find them under Ready-made, on the Words tab.",
            ),
            Kind::Start => (
                "Save as a preset",
                "You find it under New from. It keeps the sound, words and picture.",
            ),
        };
        ui.label(RichText::new(title).font(display(22.0)).color(colors().ink));
        ui.label(soft(about));
        ui.add_space(4.0);
        let field = TextEdit::singleline(&mut name)
            .id(Id::unique("preset name"))
            .hint_text("Name")
            .char_limit(MAX_NAME_CHARS)
            .desired_width(f32::INFINITY)
            .margin(vec2(8.0, 6.0));
        let field = text_box(ui, field);
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        // Ready to type at once.
        if ui.memory(|m| m.focused().is_none()) && !entered {
            field.request_focus();
        }
        let replaces = self.presets.has(kind, &name);
        ui.label(soft(if replaces {
            "This replaces the one you have with that name."
        } else {
            ""
        }));
        let named = !presets::tidy(&name).is_empty();
        let word = if replaces { "Replace" } else { "Save" };
        let (mut save, mut cancel) = (entered && named, false);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            save |= ui.add_enabled(named, strong_button(word)).clicked();
            cancel = ui.button("Cancel").clicked();
        });
        if save && !self.keep_preset(kind, &name) {
            return Some(Asking::Name(kind, name));
        }
        (!save && !cancel).then_some(Asking::Name(kind, name))
    }

    fn ask_remove(&mut self, ui: &mut Ui, kind: Kind, name: String) -> Option<Asking> {
        let title = RichText::new(format!("Remove {name}?")).font(display(22.0));
        ui.label(title.color(colors().ink));
        ui.label(soft(
            "It goes away from the menu for good. Your open project stays as it is.",
        ));
        ui.add_space(8.0);
        let (mut remove, mut keep) = (false, false);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = ui.add(strong_button("Remove")).clicked();
            keep = ui.button("Keep it").clicked();
        });
        if remove {
            let done = self.change_presets(|p| Ok(p.without(kind, &name)));
            if done {
                self.say(format!("Removed {name}"), false);
            }
        }
        (!remove && !keep).then_some(Asking::Remove(kind, name))
    }

    /// Says whether it worked.
    pub(super) fn keep_preset(&mut self, kind: Kind, name: &str) -> bool {
        let project = self.project.clone();
        let done = self.change_presets(|p| match kind {
            Kind::Theme => p.with_theme(name, &project.words),
            Kind::Start => p.with_start(name, &project),
        });
        if done {
            self.say(format!("Saved {}", presets::tidy(name)), false);
        }
        done
    }

    fn change_presets(&mut self, edit: impl FnOnce(&Presets) -> anyhow::Result<Presets>) -> bool {
        let changed = self
            .presets_file
            .as_deref()
            .context("There is no place on this computer to keep it.")
            .and_then(|file| presets::change(file, edit));
        match changed {
            Ok(presets) => {
                self.presets = presets;
                true
            }
            Err(error) => {
                self.say(format!("{error:#}"), true);
                false
            }
        }
    }
}

//! The Words tab: what is said, and by whom.

use super::theme::*;
use super::widgets::{choice, clock, row_label, slider_row};
use super::{Action, App};
use crate::model::{MAX_LINE_CHARS, MAX_LINES, VoiceSource};
use crate::natural;
use crate::phrases::{self, THEMES};
use crate::voice_pack::{self, Pack};
use eframe::egui::{
    Button, ComboBox, CornerRadius, ProgressBar, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2,
};

impl App {
    pub(super) fn words_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(heading("Affirmations"));
            let words = &mut self.project.words;
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| {
                    ui.checkbox(&mut words.enabled, "Use words");
                },
            );
        });
        if !self.project.words.enabled {
            ui.label(soft("Words are off. Only the sound and picture play."));
            return;
        }
        ScrollArea::vertical()
            .id_salt("affirmations")
            .max_height(200.0)
            .min_scrolled_height(200.0)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.project.words.text)
                        .hint_text("One sentence per line, for example:\nI am calm\nI sleep deeply")
                        .char_limit(MAX_LINES * MAX_LINE_CHARS)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY)
                        .margin(vec2(10.0, 8.0)),
                );
            });
        ui.horizontal(|ui| {
            ui.label(soft(self.word_summary()));
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| self.ready_made_menu(ui),
            );
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(heading("Voice"));
            ui.with_layout(
                eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                |ui| self.natural_voices_button(ui),
            );
        });
        let mut own = matches!(self.project.words.source, VoiceSource::File(_)) || self.own_voice;
        let before = own;
        choice(
            ui,
            &mut own,
            &[(false, "Computer voice"), (true, "My own voice")],
        );
        if own != before {
            self.own_voice = own;
            if !own {
                self.project.words.source = VoiceSource::Spoken;
            }
        }
        if own {
            self.own_voice_controls(ui);
        } else {
            self.computer_voice_controls(ui);
        }
        let words = &mut self.project.words;
        slider_row(ui, "Pause", &mut words.gap_seconds, 0.0..=10.0, |v| {
            format!("{v:.1} s")
        });
        ui.horizontal(|ui| {
            row_label(ui, "Voices at once");
            choice(
                ui,
                &mut words.layers,
                &[(1, "1"), (2, "2"), (3, "3"), (4, "4")],
            );
        });
    }

    fn ready_made_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Ready-made…", |ui| {
            ui.label(soft("Adds sentences you can change"));
            for theme in THEMES {
                let button = ui.button(theme.name).on_hover_text(theme.lines.join("\n"));
                if button.clicked() {
                    let words = &mut self.project.words;
                    words.text = phrases::add_to(&words.text, theme);
                    ui.close();
                }
            }
        });
    }

    fn word_summary(&self) -> String {
        let count = self.project.words.lines().len();
        if self.preparing {
            let ready = self.preparer.lines_ready();
            return if ready > 0 && ready < count {
                format!("Preparing the voice, {ready} of {count}…")
            } else {
                format!("{count} lines, preparing the voice…")
            };
        }
        let speech: f32 = self.assets.voice.iter().map(|c| c.seconds()).sum();
        let pauses = self.assets.voice.len() as f32 * self.project.words.gap_seconds;
        match count {
            _ if self.assets.voice.is_empty() => "Nothing to say yet.".into(),
            1 => format!(
                "1 line, repeats every {}",
                clock(f64::from(speech + pauses))
            ),
            _ => format!(
                "{count} lines, repeats every {}",
                clock(f64::from(speech + pauses))
            ),
        }
    }

    fn computer_voice_controls(&mut self, ui: &mut Ui) {
        let words = &mut self.project.words;
        let natural = natural::find(&words.voice_id);
        let chosen = match natural {
            Some(voice) => voice.name,
            None => self
                .voices
                .iter()
                .find(|v| v.id == words.voice_id)
                .map_or("Default voice", |v| v.name.as_str()),
        };
        ComboBox::from_id_salt("voice")
            .width(ui.available_width())
            .height(420.0)
            .selected_text(chosen)
            .show_ui(ui, |ui| {
                for pack in Pack::ALL
                    .into_iter()
                    .filter(|p| voice_pack::is_installed(*p))
                {
                    for voice in natural::VOICES.iter().filter(|v| v.pack == pack) {
                        ui.selectable_value(&mut words.voice_id, voice.id.into(), voice.name);
                    }
                    ui.separator();
                }
                ui.selectable_value(&mut words.voice_id, String::new(), "Default voice");
                for voice in &self.voices {
                    ui.selectable_value(&mut words.voice_id, voice.id.clone(), &voice.name);
                }
            });
        if natural.is_some_and(|voice| !voice_pack::is_installed(voice.pack)) {
            ui.label(soft(
                "This voice is not on this computer yet, so the Windows voice speaks.",
            ));
        }
        slider_row(ui, "Speed", &mut words.speed, 0.5..=3.0, |v| {
            format!("{v:.1}×")
        });
    }

    /// Shown on every tab, so a running microphone is never out of sight.
    pub(super) fn recording_controls(&mut self, ui: &mut Ui) {
        let Some(recorder) = &self.recorder else {
            return;
        };
        let stop = Button::new(RichText::new("Stop recording").color(colors().on_sea))
            .fill(colors().coral)
            .stroke(Stroke::NONE);
        ui.horizontal(|ui| {
            if ui.add(stop).clicked() {
                recorder.stop();
            }
            ui.label(clock(f64::from(recorder.seconds())));
        });
        ui.add(
            ProgressBar::new(recorder.level().min(1.0).sqrt())
                .fill(colors().coral)
                .desired_height(6.0)
                .corner_radius(CornerRadius::same(3)),
        );
        ui.add_space(8.0);
    }

    fn own_voice_controls(&mut self, ui: &mut Ui) {
        if self.recorder.is_some() {
            return;
        }
        ui.horizontal(|ui| {
            if ui.button("Record").clicked() {
                self.action = Some(Action::Record);
            }
            if ui.button("Choose a file…").clicked() {
                self.action = Some(Action::PickVoice);
            }
        });
        if let VoiceSource::File(path) = &self.project.words.source {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.label(soft(format!("Using {name}")));
        } else {
            ui.label(soft(
                "Read your lines aloud. The recording repeats and stays on this computer. Until \
                 then you hear the computer voice.",
            ));
        }
        ui.label(soft("The lines above still appear on the picture."));
    }
}

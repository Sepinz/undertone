//! The sound journey's card on the Sound tab. While it shows the end, the
//! controls under it change how everything sounds at the end.

use super::App;
use super::sound::card;
use super::theme::*;
use super::widgets::{choice, clock, remove_button, row_label, short_number, slider_row};
use crate::journey::Starter;
use crate::model::{AmbienceLayer, MAX_MINUTES, MIN_MINUTES};
use eframe::egui::{Align, DragValue, Layout, Ui};

impl App {
    /// The ambience being worked on: at the start, or at the end.
    pub(super) fn shown_ambience(&mut self) -> &mut Vec<AmbienceLayer> {
        match &mut self.project.journey {
            Some(journey) if self.at_journey_end => &mut journey.ambience,
            _ => &mut self.project.ambience,
        }
    }

    pub(super) fn journey_menu(&mut self, ui: &mut Ui) {
        let button = ui.menu_button("Sound journey…", |ui| {
            for (starter, name, about) in Starter::ALL {
                if ui.button(name).on_hover_text(about).clicked() {
                    self.project.begin_journey(starter);
                    // Your own journey starts out unchanged, so go to the part to change.
                    self.show_journey_side(starter == Starter::Own);
                    ui.close();
                }
            }
        });
        button
            .response
            .on_hover_text("The sound slowly changes from beginning to end");
    }

    /// Goes to the start or the end, for the eyes and for the ears.
    fn show_journey_side(&mut self, end: bool) {
        self.at_journey_end = end;
        if self.player.is_playing() {
            let at = if end {
                self.project.journey_end_seconds()
            } else {
                0.0
            };
            self.player.jump_to(at);
        }
    }

    pub(super) fn journey_card(&mut self, ui: &mut Ui) {
        if self.project.journey.is_none() {
            return;
        }
        card().show(ui, |ui| {
            let mut stop = false;
            ui.horizontal(|ui| {
                ui.label(heading("Sound journey"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    stop = remove_button(ui, "Remove the journey and keep the start");
                });
            });
            let night = self.project.is_night();
            let names = if night {
                ["Falling asleep", "Deep sleep"]
            } else {
                ["Start", "End"]
            };
            let mut end = self.at_journey_end;
            choice(ui, &mut end, &[(false, names[0]), (true, names[1])]);
            if end != self.at_journey_end {
                self.show_journey_side(end);
            }
            ui.label(soft(match (night, end) {
                (true, true) => "Everything below is how it sounds in deep sleep.",
                (true, false) => "Everything below is how it sounds while falling asleep.",
                (false, true) => "Everything below is how it sounds at the end.",
                (false, false) => "Everything below is how it sounds at the start.",
            }));
            ui.horizontal(|ui| {
                row_label(ui, "Takes");
                ui.add(
                    DragValue::new(&mut self.project.minutes)
                        .range(MIN_MINUTES..=MAX_MINUTES)
                        .speed(0.25)
                        .custom_formatter(|m, _| short_number(m))
                        .suffix(" minutes"),
                )
                .on_hover_text("Also the length of your export");
            });
            self.journey_position(ui);
            if stop {
                self.project.end_journey();
                self.at_journey_end = false;
            }
        });
        ui.add_space(6.0);
    }

    /// Where the journey is now. Dragging it lets every part be heard.
    fn journey_position(&mut self, ui: &mut Ui) {
        let total = self.project.seconds() as f32;
        let playing = self.player.is_playing();
        let now = if playing {
            (self.player.journey_seconds() as f32).min(total)
        } else {
            0.0
        };
        let mut wanted = now;
        ui.add_enabled_ui(playing, |ui| {
            let show = |at: f32| clock(f64::from(at));
            slider_row(ui, "Listen at", &mut wanted, 0.0..=total, show)
                .on_disabled_hover_text("Press play first");
        });
        if wanted != now {
            self.player.jump_to(f64::from(wanted));
        }
    }
}

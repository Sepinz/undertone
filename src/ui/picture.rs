//! The Picture tab.

use super::theme::*;
use super::widgets::{choice, percent, slider_row, swatch};
use super::{Action, App};
use crate::model::{Backdrop, FrameSize, MAX_FLASHES_PER_SECOND, TextMode};
use crate::visual::PALETTES;
use eframe::egui::Ui;

/// The backdrop without its file, so it can be a choice in a row.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drift,
    Ripples,
    Stars,
    Plain,
    Own,
}

impl App {
    pub(super) fn picture_tab(&mut self, ui: &mut Ui) {
        ui.label(heading("Backdrop"));
        let picture = &mut self.project.picture;
        let now = match picture.backdrop {
            Backdrop::Drift => Kind::Drift,
            Backdrop::Ripples => Kind::Ripples,
            Backdrop::Stars => Kind::Stars,
            Backdrop::Plain => Kind::Plain,
            Backdrop::Image(_) | Backdrop::Video(_) => Kind::Own,
        };
        let mut kind = now;
        choice(
            ui,
            &mut kind,
            &[
                (Kind::Drift, "Drift"),
                (Kind::Ripples, "Ripples"),
                (Kind::Stars, "Stars"),
                (Kind::Plain, "Still"),
            ],
        );
        if kind != now {
            picture.backdrop = match kind {
                Kind::Drift => Backdrop::Drift,
                Kind::Ripples => Backdrop::Ripples,
                Kind::Stars => Backdrop::Stars,
                Kind::Plain | Kind::Own => Backdrop::Plain,
            };
        }
        if ui.button("Use my own picture or video…").clicked() {
            self.action = Some(Action::PickBackdrop);
        }
        if let Backdrop::Image(path) | Backdrop::Video(path) = &picture.backdrop {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.label(soft(format!("Using {name}")));
        } else {
            let width = (ui.available_width() - 40.0) / PALETTES.len() as f32;
            ui.horizontal(|ui| {
                for (i, palette) in PALETTES.iter().enumerate() {
                    if swatch(
                        ui,
                        palette.name,
                        &palette.colors,
                        picture.palette == i,
                        width,
                    ) {
                        picture.palette = i;
                    }
                }
            });
        }
        ui.add_space(12.0);
        self.words_on_screen(ui);
        ui.add_space(12.0);
        ui.label(heading("Shape"));
        let sizes = FrameSize::ALL.map(|size| {
            let short = match size {
                FrameSize::Wide1080 => "1080p",
                FrameSize::Wide720 => "720p",
                FrameSize::Tall => "Tall",
                FrameSize::Square => "Square",
            };
            (size, short)
        });
        choice(ui, &mut self.project.frame_size, &sizes);
    }

    fn words_on_screen(&mut self, ui: &mut Ui) {
        let picture = &mut self.project.picture;
        ui.label(heading("Words on screen"));
        choice(
            ui,
            &mut picture.text_mode,
            &[
                (TextMode::Off, "Off"),
                (TextMode::Faint, "Faint"),
                (TextMode::Flash, "Flash"),
            ],
        );
        if picture.text_mode == TextMode::Off {
            return;
        }
        slider_row(
            ui,
            "Strength",
            &mut picture.text_opacity,
            0.02..=1.0,
            percent,
        );
        slider_row(ui, "Size", &mut picture.text_size, 0.02..=0.2, |v| {
            format!("{:.0}", v * 100.0)
        });
        let fastest = 1.0 / MAX_FLASHES_PER_SECOND;
        slider_row(
            ui,
            "New line every",
            &mut picture.every_seconds,
            fastest..=20.0,
            |v| format!("{v:.1} s"),
        );
        if picture.text_mode == TextMode::Flash {
            slider_row(
                ui,
                "Flash length",
                &mut picture.flash_ms,
                30.0..=500.0,
                |v| format!("{v:.0} ms"),
            );
            ui.label(soft(
                "Never more than 2 flashes a second, to stay clear of the range that can \
                 trigger seizures.",
            ));
        }
        ui.checkbox(&mut picture.scatter, "Move each line to a new spot");
    }
}

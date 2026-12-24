//! The Export window.

use super::theme::*;
use super::widgets::{choice, row_label, short_number, slider_row, strong_button};
use super::{Action, App};
use crate::export::Stage;
use crate::ffmpeg;
use crate::model::{Format, FrameSize, MAX_MINUTES, MIN_MINUTES, Project};
use eframe::egui::{
    Align, ComboBox, CornerRadius, DragValue, Frame, Id, Layout, Modal, ProgressBar, RichText, Ui,
};

const LENGTHS: [(f32, &str); 6] = [
    (5.0, "5 min"),
    (10.0, "10 min"),
    (30.0, "30 min"),
    (60.0, "1 hour"),
    (180.0, "3 hours"),
    (480.0, "8 hours"),
];

/// A rough size, so an 8 hour export is not a surprise.
pub fn estimated_megabytes(project: &Project) -> f64 {
    let kilobits = match project.format {
        Format::Wav => 1536.0,
        Format::Mp3 => 320.0,
        Format::M4a => 256.0,
        Format::Mp4 => 256.0 + 1200.0,
    };
    project.seconds() * kilobits / 8.0 / 1000.0
}

impl App {
    pub(super) fn export_window(&mut self, ui: &mut Ui) {
        if !self.show_export {
            return;
        }
        let response = Modal::new(Id::unique("export"))
            .frame(Frame::popup(&ui.ctx().global_style()).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(
                    RichText::new("Export")
                        .font(display(22.0))
                        .color(colors().ink),
                );
                ui.add_space(4.0);
                if self.running.is_some() {
                    self.export_progress(ui);
                } else {
                    self.export_settings(ui);
                }
            });
        if response.should_close() && self.running.is_none() {
            self.show_export = false;
        }
    }

    fn export_settings(&mut self, ui: &mut Ui) {
        let project = &mut self.project;
        ui.horizontal(|ui| {
            row_label(ui, "Make");
            ComboBox::from_id_salt("format")
                .width(ui.available_width())
                .selected_text(project.format.label())
                .show_ui(ui, |ui| {
                    for format in Format::ALL {
                        ui.selectable_value(&mut project.format, format, format.label());
                    }
                });
        });
        if project.format == Format::Mp4 {
            let sizes = FrameSize::ALL.map(|size| (size, size.label()));
            ui.horizontal(|ui| {
                row_label(ui, "Shape");
                ComboBox::from_id_salt("shape")
                    .width(ui.available_width())
                    .selected_text(project.frame_size.label())
                    .show_ui(ui, |ui| {
                        for (size, label) in sizes {
                            ui.selectable_value(&mut project.frame_size, size, label);
                        }
                    });
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            row_label(ui, "Length");
            ui.add(
                DragValue::new(&mut project.minutes)
                    .range(MIN_MINUTES..=MAX_MINUTES)
                    .speed(0.25)
                    .custom_formatter(|m, _| short_number(m))
                    .suffix(" minutes"),
            );
        });
        choice(ui, &mut project.minutes, &LENGTHS[..3]);
        choice(ui, &mut project.minutes, &LENGTHS[3..]);
        slider_row(
            ui,
            "Fade in/out",
            &mut project.fade_seconds,
            0.0..=30.0,
            |v| format!("{v:.0} s"),
        );
        let size = estimated_megabytes(project);
        let size = if size >= 1000.0 {
            format!("about {:.1} GB", size / 1000.0)
        } else {
            format!("about {size:.0} MB")
        };
        let format = project.format;
        ui.label(soft(format!("File size: {size}")));
        if project.journey.is_some() {
            ui.label(soft("Your sound journey takes the whole length."));
        }
        let missing = format != Format::Wav && ffmpeg::find().is_none();
        if missing {
            ui.label(RichText::new(ffmpeg::MISSING).color(colors().coral));
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ready = !missing && !self.preparing;
            let text = if self.preparing {
                "Preparing the voice…"
            } else {
                "Choose where to save…"
            };
            if ui.add_enabled(ready, strong_button(text)).clicked() {
                self.action = Some(Action::Export);
            }
            if ui.button("Close").clicked() {
                self.show_export = false;
            }
        });
    }

    fn export_progress(&mut self, ui: &mut Ui) {
        let Some(running) = &self.running else { return };
        let (stage, part) = running.progress();
        let text = match stage {
            _ if running.is_cancelled() => "Stopping…",
            Stage::Picture => "Drawing the picture",
            Stage::Sound => "Mixing the sound",
        };
        ui.label(text);
        ui.add(
            ProgressBar::new(part)
                .fill(colors().sea)
                .desired_height(10.0)
                .corner_radius(CornerRadius::same(5)),
        );
        let name = running.target.file_name().unwrap_or_default();
        ui.label(soft(name.to_string_lossy()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Cancel").clicked() {
                running.cancel();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_estimates_are_sane() {
        let of = |format, minutes| {
            estimated_megabytes(&Project {
                format,
                minutes,
                ..Default::default()
            })
        };
        assert!((of(Format::Wav, 1.0) - 11.5).abs() < 0.1);
        assert!(of(Format::M4a, 60.0) < of(Format::Mp4, 60.0));
    }
}

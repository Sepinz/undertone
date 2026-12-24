//! The picture as it will look, and the controls under it.

use super::theme::*;
use super::widgets::{clock, percent, play_button, slider_row};
use super::{
    App,
    preview::{Look, RESTING},
};
use crate::visual::schedule::FPS;
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Shape, Stroke,
    TextureOptions, Ui, epaint::RectShape, pos2, vec2,
};

impl App {
    pub(super) fn stage(&mut self, ui: &mut Ui) {
        self.refresh_picture(ui);
        let area = ui.available_size();
        let transport = 66.0;
        let room = vec2(area.x, (area.y - transport).max(60.0));
        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
        let (w, h) = self.project.frame_size.pixels();
        let scale = (rect.width() / w as f32).min(rect.height() / h as f32);
        let frame = Rect::from_center_size(rect.center(), vec2(w as f32, h as f32) * scale);
        let round = CornerRadius::same(10);
        match (&self.texture, &self.picture_problem) {
            (_, Some(problem)) => {
                ui.painter().rect_filled(frame, round, colors().sea_deep);
                ui.painter().text(
                    frame.center(),
                    Align2::CENTER_CENTER,
                    problem,
                    FontId::proportional(14.5),
                    ON_DARK_CORAL,
                );
            }
            (Some(texture), None) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                // Only while falling asleep. Otherwise the picture is shown as
                // it will be exported.
                let asleep_soon = self.settings.night && self.player.sleep_left().is_some();
                let light = Color32::from_gray(if asleep_soon { 105 } else { 255 });
                let image = RectShape::filled(frame, round, light).with_texture(texture.id(), uv);
                ui.painter().add(Shape::Rect(image));
            }
            (None, None) => {
                ui.painter().rect_filled(frame, round, colors().sea_deep);
            }
        }
        self.transport(ui);
    }

    fn refresh_picture(&mut self, ui: &Ui) {
        if let Some(drawn) = self.preview.take() {
            match drawn.result {
                Ok(image) => {
                    let options = TextureOptions::LINEAR;
                    match &mut self.texture {
                        Some(texture) => texture.set(image, options),
                        None => {
                            self.texture = Some(ui.ctx().load_texture("stage", image, options));
                        }
                    }
                    self.picture_problem = None;
                }
                Err(problem) => self.picture_problem = Some(problem),
            }
            self.drawn = Some((drawn.look, drawn.frame));
        }
        let look = Look::of(&self.project);
        let frame = if self.player.is_playing() {
            (self.player.seconds() * f64::from(FPS)) as u32
        } else {
            RESTING
        };
        let up_to_date = self
            .drawn
            .as_ref()
            .is_some_and(|(old, at)| *old == look && *at == frame);
        // A broken file is not tried again until something about it changes.
        let hopeless = self.picture_problem.is_some()
            && self.drawn.as_ref().is_some_and(|(old, _)| *old == look);
        if !up_to_date && !hopeless {
            self.preview.request(look, frame);
        }
    }

    fn transport(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let playing = self.player.is_playing();
            if play_button(ui, playing).clicked() {
                self.toggle_play(ui.ctx());
            }
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let time = if playing { self.player.seconds() } else { 0.0 };
                ui.label(
                    RichText::new(clock(time))
                        .font(display(21.0))
                        .color(colors().ink),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    self.sleep_menu(ui);
                    self.veil_menu(ui);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.allocate_ui(vec2(250.0, 30.0), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        slider_row(ui, "Volume", &mut self.project.master, 0.0..=1.0, percent);
                    });
                });
                self.notice_line(ui);
            });
        });
    }

    fn notice_line(&mut self, ui: &mut Ui) {
        let Some(notice) = &self.notice else { return };
        let color = if notice.is_problem {
            colors().coral
        } else {
            colors().sea
        };
        let text = RichText::new(&notice.text).color(color);
        let mut dismissed = false;
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.set_max_width((ui.available_width() - 12.0).max(80.0));
            let label = eframe::egui::Label::new(text).truncate();
            ui.add(label).on_hover_text(&notice.text);
            if let Some(file) = &notice.file
                && ui.button("Show file").clicked()
            {
                super::show_in_folder(file);
            }
            if notice.stays {
                dismissed = super::widgets::remove_button(ui, "Dismiss");
            }
        });
        if dismissed {
            self.notice = None;
        }
    }
}

/// A thin outline used around dark areas.
pub(super) fn hairline() -> Stroke {
    Stroke::new(1.0, colors().sea_deep)
}

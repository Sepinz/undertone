//! The window for getting the natural voices.

use super::App;
use super::sound::card;
use super::theme::*;
use super::widgets::strong_button;
use crate::natural;
use crate::voice_pack::{self, Download, Pack};
use eframe::egui::{
    Align, Button, CornerRadius, Frame, Id, Layout, Modal, ProgressBar, RichText, Ui,
};

impl App {
    pub(super) fn natural_voices_button(&mut self, ui: &mut Ui) {
        let text = match &self.getting_voice {
            Some(download) => format!("Downloading, {:.0}%", download.progress() * 100.0),
            None => "Natural voices…".into(),
        };
        if ui.button(text).clicked() {
            self.show_voices = true;
        }
    }

    pub(super) fn voices_window(&mut self, ui: &mut Ui) {
        if !self.show_voices {
            return;
        }
        let response = Modal::new(Id::unique("voices"))
            .frame(Frame::popup(&ui.ctx().global_style()).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(
                    RichText::new("Natural voices")
                        .font(display(22.0))
                        .color(colors().ink),
                );
                ui.label(soft(
                    "They sound more like a person than the Windows voice. Free, and in English. \
                     After the download your words never leave this computer.",
                ));
                ui.add_space(4.0);
                for pack in Pack::ALL {
                    card().show(ui, |ui| self.pack_card(ui, pack));
                    ui.add_space(4.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        self.show_voices = false;
                    }
                });
            });
        if response.should_close() {
            self.show_voices = false;
        }
    }

    fn pack_card(&mut self, ui: &mut Ui, pack: Pack) {
        ui.set_width(ui.available_width());
        ui.label(heading(pack.name()));
        ui.label(soft(pack.about()));
        match &self.getting_voice {
            Some(download) if download.pack == pack => download_progress(ui, download),
            other => {
                let busy = other.is_some();
                ui.horizontal(|ui| {
                    if voice_pack::is_installed(pack) {
                        ui.label("Ready. Choose it in the list of voices.");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let remove = ui.add_enabled(!busy, Button::new("Remove"));
                            if remove.clicked() {
                                self.remove_voice(pack);
                            }
                        });
                    } else {
                        let text = format!("Download, {} MB", pack.megabytes());
                        if ui.add_enabled(!busy, strong_button(&text)).clicked() {
                            self.get_voice(pack, ui.ctx());
                        }
                    }
                });
            }
        }
    }

    fn get_voice(&mut self, pack: Pack, ctx: &eframe::egui::Context) {
        let ctx = ctx.clone();
        match Download::start(pack, move || ctx.request_repaint()) {
            Ok(download) => {
                self.getting_voice = Some(download);
                self.use_new_voice = true;
            }
            Err(error) => self.say(format!("{error:#}"), true),
        }
    }

    fn remove_voice(&mut self, pack: Pack) {
        if let Err(error) = voice_pack::remove(pack) {
            self.say(format!("{error:#}"), true);
        }
    }

    pub(super) fn collect_voice(&mut self) {
        let Some(result) = self.getting_voice.as_ref().and_then(Download::result) else {
            return;
        };
        let Some(download) = self.getting_voice.take() else {
            return;
        };
        match result {
            Ok(()) => {
                let first = natural::VOICES.iter().find(|v| v.pack == download.pack);
                let words = &mut self.project.words;
                // Use it right away, unless another natural voice was chosen.
                if self.use_new_voice
                    && let Some(voice) = first
                    && natural::ready(&words.voice_id).is_none()
                {
                    words.voice_id = voice.id.into();
                }
                self.say("The natural voices are ready.", false);
            }
            Err(_) if download.is_cancelled() => {}
            Err(error) => {
                // The window would cover the message.
                self.show_voices = false;
                self.say(format!("{error:#}"), true);
            }
        }
    }
}

fn download_progress(ui: &mut Ui, download: &Download) {
    let text = match download.progress() {
        _ if download.is_cancelled() => "Stopping…",
        part if part >= 1.0 => "Checking and unpacking",
        _ => "Downloading",
    };
    ui.label(text);
    ui.add(
        ProgressBar::new(download.progress())
            .fill(colors().sea)
            .desired_height(10.0)
            .corner_radius(CornerRadius::same(5)),
    );
    if ui.button("Cancel").clicked() {
        download.cancel();
    }
}

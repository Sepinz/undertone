//! Asks before unsaved work is left behind. Closing the main window is safe,
//! because it keeps its work by itself.

use super::theme::*;
use super::widgets::strong_button;
use super::{Action, App};
use crate::model::Project;
use eframe::egui::{Align, Context, Frame, Id, Layout, Modal, RichText, Ui, ViewportCommand};
use std::path::PathBuf;

/// What the person is leaving the current project for.
pub(super) enum Leaving {
    Close,
    New(Box<Project>),
    Open(PathBuf),
}

impl App {
    fn is_unsaved(&self) -> bool {
        self.saved.as_ref() != Some(&self.project)
    }

    pub(super) fn closing_loses_work(&self) -> bool {
        self.session.is_none() && self.is_unsaved()
    }

    pub fn explain_second_window(&mut self) {
        let text = "This is a second window. Save before closing it.";
        self.say(text, false);
    }

    /// Stops the window from closing while there is something to ask.
    pub(super) fn hold_close(&mut self, ctx: &Context) {
        let (closing, minimized) = ctx.input(|i| {
            let window = i.viewport();
            (window.close_requested(), window.minimized == Some(true))
        });
        if !closing || self.may_close || !self.closing_loses_work() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        self.leaving = Some(Leaving::Close);
        if minimized {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        ctx.request_repaint();
    }

    /// Goes to another project, after asking if this one is not saved.
    pub(super) fn leave_for(&mut self, leaving: Leaving, ctx: &Context) {
        if self.is_unsaved() {
            self.leaving = Some(leaving);
            ctx.request_repaint();
        } else {
            self.leave(leaving, ctx);
        }
    }

    fn leave(&mut self, leaving: Leaving, ctx: &Context) {
        match leaving {
            Leaving::Close => {
                self.may_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Leaving::New(project) => self.start_from(*project),
            Leaving::Open(path) => self.open_project(&path),
        }
    }

    /// Stays here when the save window was cancelled or saving failed.
    pub(super) fn leave_if_saved(&mut self, ctx: &Context) {
        if let Some(leaving) = self.leaving.take()
            && !self.is_unsaved()
        {
            self.leave(leaving, ctx);
        }
    }

    pub(super) fn ask_before_leaving(&mut self, ui: &mut Ui) {
        let about = match self.leaving {
            None => return,
            Some(Leaving::Close) => "They are lost if you close without saving.",
            Some(_) => "Save this project before you go to another one.",
        };
        let response = Modal::new(Id::unique("leaving"))
            .frame(Frame::popup(&ui.ctx().global_style()).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                let title = RichText::new("Save your changes?").font(display(22.0));
                ui.label(title.color(colors().ink));
                ui.label(soft(about));
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(strong_button("Save")).clicked() {
                        self.action = Some(Action::SaveAndLeave);
                    }
                    if ui.button("Don't save").clicked()
                        && let Some(leaving) = self.leaving.take()
                    {
                        self.leave(leaving, ui.ctx());
                    }
                    if ui.button("Keep working").clicked() {
                        self.leaving = None;
                    }
                });
            });
        if response.should_close() {
            self.leaving = None;
        }
    }
}

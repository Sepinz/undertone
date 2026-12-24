//! "Over my screen": the picture lies faintly over everything while the user
//! works. It has its own thread, so it goes on while the app is minimized.

#[cfg_attr(not(windows), path = "nowhere.rs")]
mod window;

use super::App;
use super::preview::{Look, Studio};
use super::theme::*;
use super::widgets::{link_menu, slider_row, strong_button};
use crate::settings::{MAX_VEIL, MIN_VEIL, Settings};
use crate::visual::schedule::FPS;
use eframe::egui::Ui;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use window::Pane;

/// Enough for slow pictures, and easy on the computer.
const RELAXED: Duration = Duration::from_millis(100);
const QUICK: Duration = Duration::from_millis(33);
const FADE_IN: Duration = Duration::from_millis(1500);

enum Order {
    Show(Box<Look>),
    /// In percent.
    Strength(u8),
}

pub struct Veil {
    /// Letting go of this ends the thread.
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
    problems: Receiver<String>,
    shown: Look,
}

impl Veil {
    pub fn start(look: Look, strength: u8, wake: impl Fn() + Send + 'static) -> Self {
        let (orders, taken) = channel();
        let (tell, problems) = channel();
        let first = look.clone();
        let thread = std::thread::spawn(move || {
            if let Err(error) = run(first, strength, &taken) {
                let _ = tell.send(format!("{error:#}"));
                wake();
            }
        });
        Self {
            orders: Some(orders),
            thread: Some(thread),
            problems,
            shown: look,
        }
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            // If the thread is gone, `problem` says why.
            let _ = orders.send(order);
        }
    }

    fn show(&mut self, look: Look) {
        if look != self.shown {
            self.order(Order::Show(Box::new(look.clone())));
            self.shown = look;
        }
    }

    fn problem(&self) -> Option<String> {
        self.problems.try_recv().ok()
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            // It can only have failed at drawing, and there is nothing left to draw.
            let _ = thread.join();
        }
    }
}

fn run(look: Look, strength: u8, orders: &Receiver<Order>) -> anyhow::Result<()> {
    let mut pane = Pane::open()?;
    let (mut look, mut strength) = (look, strength);
    let mut studio: Option<Studio> = None;
    let start = Instant::now();
    loop {
        let began = Instant::now();
        let wanted = look.over_screen(pane.size());
        let mut current = match studio.take() {
            Some(current) if current.is_for(&wanted) => current,
            old => Studio::new(&wanted, old)?,
        };
        let frame = (start.elapsed().as_secs_f64() * f64::from(FPS)) as u32;
        pane.show(current.draw(frame)?)?;
        studio = Some(current);
        let fade = (start.elapsed().as_secs_f32() / FADE_IN.as_secs_f32()).min(1.0);
        pane.set_strength(f32::from(strength) / 100.0 * fade)?;
        pane.look_after();
        let step = if look.is_quick() { QUICK } else { RELAXED };
        let mut waited = orders.recv_timeout(step.saturating_sub(began.elapsed()));
        // Everything that has come in at once: only the newest wish counts.
        loop {
            match waited {
                Ok(Order::Show(new)) => look = *new,
                Ok(Order::Strength(new)) => strength = new,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            waited = orders.recv_timeout(Duration::ZERO);
        }
    }
}

impl App {
    pub(super) fn veil_menu(&mut self, ui: &mut Ui) {
        let on = self.veil.is_some();
        let text = if on {
            "Over my screen: on"
        } else {
            "Over my screen"
        };
        let hint = "Lays your picture faintly over everything while you work";
        link_menu(ui, text, on, hint, |ui| {
            ui.vertical(|ui| self.veil_choices(ui, on));
        });
    }

    fn veil_choices(&mut self, ui: &mut Ui, on: bool) {
        ui.set_width(270.0);
        ui.label(soft(
            "Your picture and words lie faintly over everything while you work. Clicks go \
             straight through.",
        ));
        let mut strength = f32::from(self.settings.veil);
        let range = f32::from(MIN_VEIL)..=f32::from(MAX_VEIL);
        slider_row(ui, "Strength", &mut strength, range, |v| format!("{v:.0}%"));
        let settings = Settings {
            veil: strength.round() as u8,
            ..self.settings
        };
        if let Some(veil) = &self.veil
            && settings.veil != self.settings.veil
        {
            veil.order(Order::Strength(settings.veil));
        }
        self.change_settings(settings, ui.ctx());
        let name = if on { "Take it away" } else { "Show it" };
        if ui.add(strong_button(name)).clicked() {
            self.toggle_veil(ui.ctx());
            ui.close();
        }
    }

    fn toggle_veil(&mut self, ctx: &eframe::egui::Context) {
        if self.veil.take().is_some() {
            return;
        }
        let ctx = ctx.clone();
        let look = Look::of(&self.project);
        let wake = move || ctx.request_repaint();
        self.veil = Some(Veil::start(look, self.settings.veil, wake));
    }

    /// Follows changes to the project once they have settled.
    pub(super) fn look_after_veil(&mut self) {
        let settled = self.changed_at.is_none();
        let Some(veil) = &mut self.veil else { return };
        if let Some(problem) = veil.problem() {
            self.veil = None;
            self.say(problem, true);
        } else if settled {
            veil.show(Look::of(&self.project));
        }
    }
}

//! The sleep timer's menu, under the clock.

use super::App;
use super::theme::*;
use super::widgets::link_menu;
use crate::audio::sleep::FADE;
use eframe::egui::Ui;
use std::time::Duration;

const LENGTHS_MIN: [(u64, &str); 8] = [
    (15, "15 minutes"),
    (30, "30 minutes"),
    (45, "45 minutes"),
    (60, "1 hour"),
    (90, "1½ hours"),
    (120, "2 hours"),
    (240, "4 hours"),
    (480, "8 hours"),
];

fn in_words(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// What the button says: the choice, or the time left while playing.
fn label(length: Option<Duration>, left: Option<Duration>) -> String {
    let up = |time: Duration| in_words(time.as_secs().div_ceil(60).max(1));
    match (length, left) {
        (None, _) => "Sleep timer".to_owned(),
        (Some(length), None) => format!("Sleep: {}", up(length)),
        (Some(_), Some(left)) if left <= FADE => format!("Fading: {}", up(left)),
        (Some(_), Some(left)) => format!("Stops in {}", up(left)),
    }
}

impl App {
    pub(super) fn sleep_menu(&mut self, ui: &mut Ui) {
        let length = self.player.sleep_length();
        let text = label(length, self.player.sleep_left());
        let hint = "Fades the sound out and stops it while you fall asleep";
        link_menu(ui, &text, length.is_some(), hint, |ui| {
            self.sleep_choices(ui, length);
        });
    }

    fn sleep_choices(&mut self, ui: &mut Ui, now: Option<Duration>) {
        ui.label(soft("Stop the sound after"));
        let lengths = LENGTHS_MIN.map(|(m, name)| (name, Some(Duration::from_secs(m * 60))));
        for (name, length) in [("Off", None)].into_iter().chain(lengths) {
            if ui.selectable_label(length == now, name).clicked() {
                self.player.set_sleep(length);
                self.dim_for_sleep(ui.ctx());
                ui.close();
            }
        }
        ui.label(soft("It fades out over the last 5 minutes."));
        let mut settings = self.settings;
        ui.checkbox(&mut settings.night_with_sleep, "Also go dark");
        self.change_settings(settings, ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_says_what_will_happen() {
        let minutes = |m: u64| Some(Duration::from_secs(m * 60));
        assert_eq!(label(None, None), "Sleep timer");
        assert_eq!(label(minutes(90), None), "Sleep: 1 h 30 min");
        assert_eq!(label(minutes(60), minutes(60)), "Stops in 1 h");
        assert_eq!(label(minutes(30), minutes(4)), "Fading: 4 min");
        assert_eq!(label(minutes(30), Some(Duration::ZERO)), "Fading: 1 min");
    }
}

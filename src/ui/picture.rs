//! The Picture tab.

use super::photos::follows_photos;
use super::theme::*;
use super::widgets::{choice, percent, row_label, slider_row, swatch};
use super::{Action, App};
use crate::model::{
    Backdrop, FrameSize, MAX_COLOR_HZ, MAX_FLASHES_PER_SECOND, MAX_TEXT_SIZE, MIN_COLOR_HZ,
    MIN_TEXT_SIZE, TextMode,
};
use crate::visual::{PALETTES, tone_color};
use eframe::egui::{DragValue, Ui};

const COLOR_PRESETS: [(f32, &str); 5] = [
    (0.5, "Very slow"),
    (2.5, "Delta, sleep"),
    (6.0, "Theta, drifting"),
    (7.83, "Earth"),
    (10.0, "Alpha, relaxed"),
];

/// The backdrop without its file, so it can be a choice in a row.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drift,
    Ripples,
    Stars,
    Kaleidoscope,
    Plain,
    Movie,
    Own,
}

/// 6.75 and 7.83, but 10 rather than 10.00.
fn two_decimals(value: f64) -> String {
    format!("{}", (value * 100.0).round() / 100.0)
}

impl App {
    pub(super) fn picture_tab(&mut self, ui: &mut Ui) {
        ui.label(heading("Backdrop"));
        let picture = &mut self.project.picture;
        let now = match picture.backdrop {
            Backdrop::Drift => Kind::Drift,
            Backdrop::Ripples => Kind::Ripples,
            Backdrop::Stars => Kind::Stars,
            Backdrop::Kaleidoscope => Kind::Kaleidoscope,
            Backdrop::Plain => Kind::Plain,
            Backdrop::Photos => Kind::Movie,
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
            ],
        );
        choice(
            ui,
            &mut kind,
            &[
                (Kind::Kaleidoscope, "Kaleidoscope"),
                (Kind::Plain, "Still"),
                (Kind::Movie, "My movie"),
            ],
        );
        if kind == Kind::Movie && picture.photos.is_empty() {
            // It becomes the backdrop once there are photos.
            self.action = Some(Action::PickPhotos);
        } else if kind != now {
            picture.backdrop = match kind {
                Kind::Drift => Backdrop::Drift,
                Kind::Ripples => Backdrop::Ripples,
                Kind::Stars => Backdrop::Stars,
                Kind::Kaleidoscope => Backdrop::Kaleidoscope,
                Kind::Movie => Backdrop::Photos,
                Kind::Plain | Kind::Own => Backdrop::Plain,
            };
        }
        if self.project.picture.backdrop == Backdrop::Photos {
            self.movie_section(ui);
        } else if ui.button("Use my own picture or video…").clicked() {
            self.action = Some(Action::PickBackdrop);
        }
        let picture = &mut self.project.picture;
        if let Backdrop::Image(path) | Backdrop::Video(path) = &picture.backdrop {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.label(soft(format!("Using {name}")));
        } else if picture.backdrop != Backdrop::Photos || picture.framed {
            let tone = self.project.tones.first().map(|tone| tone.hz);
            let from_tone = picture.tone_color && tone.is_some();
            let count = PALETTES.len() + usize::from(tone.is_some());
            let width = (ui.available_width() - 8.0 * (count - 1) as f32) / count as f32;
            ui.horizontal(|ui| {
                for (i, palette) in PALETTES.iter().enumerate() {
                    if swatch(
                        ui,
                        palette.name,
                        &palette.colors,
                        picture.palette == i && !from_tone,
                        width,
                    ) {
                        picture.palette = i;
                        picture.tone_color = false;
                    }
                }
                if let Some(hz) = tone
                    && swatch(
                        ui,
                        "From your tone",
                        &tone_color::shades(hz),
                        from_tone,
                        width,
                    )
                {
                    picture.tone_color = true;
                }
            });
            if let Some(hz) = tone.filter(|_| from_tone) {
                ui.label(soft(tone_color::explain(hz)));
            }
        }
        ui.checkbox(&mut picture.breathe, "Breathing light")
            .on_hover_text(
                "Slowly brightens and dims, about 6 times a minute. Breathe in as it brightens \
                 and out as it dims, only as deep as feels good.",
            );
        self.color_frequency(ui);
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

    fn color_frequency(&mut self, ui: &mut Ui) {
        let from_sound = self.project.color_hz_from_sound();
        let chosen = &mut self.project.picture.color_hz;
        let mut on = chosen.is_some();
        ui.checkbox(&mut on, "Frequency in the color")
            .on_hover_text(
                "The blue and green in the picture pulse softly, so the picture carries a \
                 frequency of its own.",
            );
        *chosen = on.then(|| chosen.or(from_sound).unwrap_or(10.0));
        let Some(hz) = chosen else { return };
        ui.horizontal(|ui| {
            row_label(ui, "Speed");
            ui.add(
                DragValue::new(hz)
                    .range(MIN_COLOR_HZ..=MAX_COLOR_HZ)
                    .speed(0.02)
                    .custom_formatter(|hz, _| two_decimals(hz))
                    .suffix(" Hz"),
            );
            ui.menu_button("Presets", |ui| {
                let sound = from_sound.map(|hz| (hz, "Match your sound"));
                for (preset, name) in sound.into_iter().chain(COLOR_PRESETS) {
                    let number = two_decimals(preset.into());
                    if ui.button(format!("{name}   {number} Hz")).clicked() {
                        *hz = preset;
                        ui.close();
                    }
                }
            });
        });
        ui.label(soft(
            "Press Play to see it. Leave this off if flashing light bothers you or anyone \
             watching has epilepsy.",
        ));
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
        slider_row(
            ui,
            "Size",
            &mut picture.text_size,
            MIN_TEXT_SIZE..=MAX_TEXT_SIZE,
            |v| format!("{:.0}", v * 100.0),
        );
        let fastest = 1.0 / MAX_FLASHES_PER_SECOND;
        if follows_photos(picture) {
            ui.label(soft("One sentence from the Words tab on each photo."));
        } else {
            slider_row(
                ui,
                "New line every",
                &mut picture.every_seconds,
                fastest..=20.0,
                |v| format!("{v:.1} s"),
            );
        }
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
        ui.checkbox(&mut picture.mix_sizes, "Give each line a random size");
    }
}

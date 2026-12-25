//! The Sound tab: frequencies and ambience.

use super::theme::*;
use super::widgets::{
    choice, percent, pitch_ruler, remove_button, row_label, short_number, slider_row, sound_tile,
};
use super::{Action, App};
use crate::journey::ToneEnd;
use crate::model::{
    AmbienceKind, AmbienceLayer, BEAT_PRESETS, MAX_HZ, MAX_LAYERS, MIN_HZ, TONE_PRESETS, ToneLayer,
    ToneMode, Waveform,
};
use eframe::egui::{Align, DragValue, Frame, Layout, Margin, Stroke, Ui, vec2};

impl App {
    pub(super) fn sound_tab(&mut self, ui: &mut Ui) {
        self.journey_card(ui);
        self.frequencies(ui);
        ui.add_space(14.0);
        self.ambience(ui);
    }

    fn frequencies(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(heading("Frequencies"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let room = self.project.tones.len() < MAX_LAYERS;
                let add = ui.add_enabled_ui(room, |ui| ui.button("Add tone"));
                if add.inner.clicked() {
                    self.add_tone();
                }
                if self.project.journey.is_none() {
                    self.journey_menu(ui);
                }
            });
        });
        if self.project.tones.is_empty() {
            ui.label(soft("No tone yet. Add one to start with 432 Hz."));
        }
        let mut removed = None;
        for i in 0..self.project.tones.len() {
            let before = self.shown_tone(i);
            let mut tone = before.clone();
            ui.push_id(("tone", i), |ui| {
                card().show(ui, |ui| {
                    if tone_card(ui, &mut tone) {
                        removed = Some(i);
                    }
                });
            });
            if tone != before {
                self.change_tone(i, tone);
            }
        }
        if let Some(i) = removed {
            self.project.tones.remove(i);
            if let Some(journey) = &mut self.project.journey
                && i < journey.tones.len()
            {
                journey.tones.remove(i);
            }
        }
    }

    /// A new tone, the same at the start and at the end of a journey.
    pub(super) fn add_tone(&mut self) {
        let tones = &mut self.project.tones;
        let used = |hz: f32| tones.iter().any(|t| (t.hz - hz).abs() < 0.05);
        let hz = [432.0, 528.0, 639.0, 174.0]
            .into_iter()
            .find(|hz| !used(*hz));
        let tone = ToneLayer {
            hz: hz.unwrap_or(432.0),
            volume: 0.3,
            ..Default::default()
        };
        if let Some(journey) = &mut self.project.journey {
            journey.tones.push(ToneEnd::of(&tone));
        }
        tones.push(tone);
    }

    /// A tone as it is at the side of the journey that is shown.
    pub(super) fn shown_tone(&self, i: usize) -> ToneLayer {
        let tone = &self.project.tones[i];
        match &self.project.journey {
            Some(journey) if self.at_journey_end => journey
                .tones
                .get(i)
                .map_or_else(|| tone.clone(), |end| end.applied_to(tone)),
            _ => tone.clone(),
        }
    }

    pub(super) fn change_tone(&mut self, i: usize, changed: ToneLayer) {
        let tone = &mut self.project.tones[i];
        match &mut self.project.journey {
            Some(journey) if self.at_journey_end => {
                // The kind of tone is the same all the way.
                (tone.mode, tone.waveform) = (changed.mode, changed.waveform);
                if let Some(end) = journey.tones.get_mut(i) {
                    *end = ToneEnd::of(&changed);
                }
            }
            _ => *tone = changed,
        }
    }

    fn ambience(&mut self, ui: &mut Ui) {
        ui.label(heading("Ambience"));
        ui.label(soft(
            "Click to switch a sound on. Drag sideways for volume.",
        ));
        let mut own: Vec<AmbienceKind> = Vec::new();
        for layer in self.project.all_ambience() {
            if matches!(layer.kind, AmbienceKind::File(_)) && !own.contains(&layer.kind) {
                own.push(layer.kind.clone());
            }
        }
        let kinds: Vec<AmbienceKind> = AmbienceKind::BUILT_IN.into_iter().collect();
        let full = ui.available_width();
        for pair in kinds.chunks(2) {
            // The last one fills its row when it is alone.
            let width = if pair.len() == 2 {
                (full - 8.0) / 2.0
            } else {
                full
            };
            ui.horizontal(|ui| {
                for kind in pair {
                    self.tile(ui, kind, width);
                }
            });
        }
        for kind in &own {
            ui.horizontal(|ui| {
                self.tile(ui, kind, ui.available_width() - 36.0);
                if remove_button(ui, "Remove this sound") {
                    self.project.ambience.retain(|layer| layer.kind != *kind);
                    if let Some(journey) = &mut self.project.journey {
                        journey.ambience.retain(|layer| layer.kind != *kind);
                    }
                }
            });
        }
        ui.add_space(2.0);
        let room = self.shown_ambience().len() < MAX_LAYERS;
        let add = ui.add_enabled_ui(room, |ui| ui.button("Add your own sound…"));
        let add = add
            .inner
            .on_hover_text("Music, nature, anything. Repeats after 3 hours at most.");
        if add.clicked() {
            self.action = Some(Action::PickSound);
        }
    }

    fn tile(&mut self, ui: &mut Ui, kind: &AmbienceKind, width: f32) {
        let layers = self.shown_ambience();
        let found = layers.iter().position(|layer| layer.kind == *kind);
        let volume = found.map_or(0.0, |i| layers[i].volume);
        let Some(volume) = sound_tile(ui, &kind.label(), volume, width) else {
            return;
        };
        let own = matches!(kind, AmbienceKind::File(_));
        match found {
            // Your own file stays listed when it is switched off.
            Some(i) if volume > 0.0 || own => layers[i].volume = volume,
            Some(i) => drop(layers.remove(i)),
            None if layers.len() < MAX_LAYERS => {
                layers.push(AmbienceLayer {
                    kind: kind.clone(),
                    volume,
                });
            }
            None => {}
        }
    }
}

pub(super) fn card() -> Frame {
    Frame::new()
        .fill(colors().shell)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(12, 10))
}

/// Returns true when the tone should be removed.
fn tone_card(ui: &mut Ui, tone: &mut ToneLayer) -> bool {
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.scope(|ui| {
            ui.style_mut().override_font_id = Some(display(29.0));
            ui.visuals_mut().widgets.inactive.weak_bg_fill = colors().shell;
            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
            ui.spacing_mut().button_padding = vec2(2.0, 0.0);
            ui.add(
                DragValue::new(&mut tone.hz)
                    .range(MIN_HZ..=MAX_HZ)
                    .speed(0.5)
                    .custom_formatter(|hz, _| short_number(hz))
                    .suffix(" Hz"),
            )
            .on_hover_text("Drag to change, or click to type a number");
        });
        let known = TONE_PRESETS
            .iter()
            .find(|(hz, _)| (hz - tone.hz).abs() < 0.05);
        ui.label(soft(known.map_or("", |(_, name)| name)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = remove_button(ui, "Remove this tone");
            ui.menu_button("Presets", |ui| {
                for (hz, name) in TONE_PRESETS {
                    if ui.button(format!("{hz} Hz   {name}")).clicked() {
                        tone.hz = *hz;
                        ui.close();
                    }
                }
            });
        });
    });
    pitch_ruler(ui, &mut tone.hz);
    slider_row(ui, "Volume", &mut tone.volume, 0.0..=1.0, percent);
    choice(
        ui,
        &mut tone.mode,
        &[
            (ToneMode::Steady, "Steady"),
            (ToneMode::Binaural, "Binaural"),
            (ToneMode::Pulse, "Pulsing"),
            (ToneMode::Layered, "Layered"),
            (ToneMode::Circling, "Circling"),
        ],
    );
    if tone.mode != ToneMode::Steady {
        beat_row(ui, tone);
    }
    choice(
        ui,
        &mut tone.waveform,
        &[
            (Waveform::Sine, "Pure"),
            (Waveform::Warm, "Warm"),
            (Waveform::Bowl, "Singing bowl"),
        ],
    );
    remove
}

fn beat_row(ui: &mut Ui, tone: &mut ToneLayer) {
    ui.horizontal(|ui| {
        row_label(ui, "Beat");
        ui.add(
            DragValue::new(&mut tone.beat_hz)
                .range(0.5..=45.0)
                .speed(0.05)
                .custom_formatter(|hz, _| short_number(hz))
                .suffix(" Hz"),
        );
        let near = BEAT_PRESETS.iter().min_by(|one, two| {
            (one.0 - tone.beat_hz)
                .abs()
                .total_cmp(&(two.0 - tone.beat_hz).abs())
        });
        let name = near.map_or("Choose", |(_, name)| name);
        ui.menu_button(name, |ui| {
            for (hz, name) in BEAT_PRESETS {
                if ui.button(format!("{name}   {hz} Hz")).clicked() {
                    tone.beat_hz = *hz;
                    ui.close();
                }
            }
        });
    });
    ui.label(soft(match tone.mode {
        ToneMode::Binaural => {
            "Your exact tone in the left ear, a little higher in the right. Needs headphones."
        }
        ToneMode::Layered => {
            "Three pitches in each ear, your exact tone in both. Best with headphones."
        }
        ToneMode::Circling => "Moves around your head. Only works with headphones.",
        ToneMode::Steady | ToneMode::Pulse => "The tone swells in and out. Works on speakers too.",
    }));
}

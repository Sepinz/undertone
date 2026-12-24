//! The heart of the app: the background sound is the surface of the water, and
//! the words are a line you pull down underneath it.

use super::App;
use super::theme::*;
use super::widgets::{choice, keep_arrows};
use crate::dsp::mixer::Levels;
use crate::model::{MAX_DEPTH_DB, MIN_DEPTH_DB};
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Key, Mesh, Painter, Pos2, Rect, RichText,
    Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use std::collections::VecDeque;

const CORNER: u8 = 10;
pub const HISTORY: usize = 220;
/// Down to here most people still understand the words.
const CLEAR_UNTIL: f32 = 6.0;
/// Below this a voice is rarely noticed under steady noise.
const HIDDEN_FROM: f32 = 15.0;

pub fn describe(depth_db: f32) -> (&'static str, &'static str) {
    if depth_db < CLEAR_UNTIL {
        ("Clear", "You can follow the words.")
    } else if depth_db < HIDDEN_FROM {
        ("Faint", "You may notice a voice, but not every word.")
    } else {
        ("Hidden", "Most people hear only the background.")
    }
}

impl App {
    pub(super) fn depth_panel(&mut self, ui: &mut Ui) {
        let side = 250.0;
        let size = ui.available_size() - vec2(side + 18.0, 0.0);
        ui.horizontal_top(|ui| {
            self.water(ui, size);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.set_width(side);
                self.depth_side(ui);
            });
        });
    }

    fn depth_side(&mut self, ui: &mut Ui) {
        let bare = !self.project.has_background();
        let (name, meaning) = describe(self.shown_depth());
        let words = &mut self.project.words;
        let silent = words.silent;
        ui.label(
            RichText::new(if silent { "Silent" } else { name })
                .font(display(26.0))
                .color(colors().coral),
        );
        if words.enabled && bare {
            ui.label(
                RichText::new("Nothing to hide under yet. Add rain or noise on the Sound tab.")
                    .color(colors().coral),
            );
            return;
        }
        ui.label(soft(if silent {
            "The words sit above 17.5 kHz, where most adults hear nothing. Small speakers and \
             uploads to video sites often remove them."
        } else {
            meaning
        }));
        ui.add_space(2.0);
        choice(
            ui,
            &mut words.silent,
            &[(false, "Under the sound"), (true, "Silent")],
        );
        let mut solo = self.solo_voice;
        ui.checkbox(&mut solo, "Hear only the voice")
            .on_hover_text("Plays your words clearly so you can check them. Never exported.");
        if solo != self.solo_voice {
            self.solo_voice = solo;
            self.push_to_player();
            if solo && !self.player.is_playing() {
                self.toggle_play(ui.ctx());
            }
        }
    }

    /// How deep the words are, at the side of the journey that is shown.
    fn shown_depth(&self) -> f32 {
        let end = self
            .project
            .journey
            .as_ref()
            .filter(|_| self.at_journey_end);
        end.and_then(|journey| journey.depth_db)
            .unwrap_or(self.project.words.depth_db)
    }

    fn change_depth(&mut self, db: f32) {
        let db = db.round().clamp(MIN_DEPTH_DB, MAX_DEPTH_DB);
        match &mut self.project.journey {
            Some(journey) if self.at_journey_end => journey.depth_db = Some(db),
            _ => self.project.words.depth_db = db,
        }
    }

    fn water(&mut self, ui: &mut Ui, size: eframe::egui::Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::ResizeVertical);
        // Silent words float above the water and need room there.
        let sky = if self.project.words.silent {
            74.0
        } else {
            46.0
        };
        let surface = rect.top() + sky;
        let floor = rect.bottom() - 22.0;
        let to_y = |db: f32| surface + (floor - surface) * db / MAX_DEPTH_DB;
        let silent = self.project.words.silent;
        if let Some(pointer) = response.interact_pointer_pos()
            && !silent
        {
            self.change_depth((pointer.y - surface) / (floor - surface) * MAX_DEPTH_DB);
        }
        keep_arrows(ui, &response);
        if response.has_focus() && !silent {
            let step = ui.input(|i| {
                i.num_presses(Key::ArrowDown) as f32 - i.num_presses(Key::ArrowUp) as f32
            });
            if step != 0.0 {
                self.change_depth(self.shown_depth() + step);
            }
        }
        let depth = self.shown_depth();
        let words = &self.project.words;
        let active = words.enabled;
        response.widget_info(|| {
            WidgetInfo::slider(true, f64::from(depth), "Depth of the voice in decibels")
        });
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(CORNER), colors().well);
        let top = surface_line(&self.levels, rect, surface);
        // A mesh has square corners, so the rounded floor is its own shape.
        let mut bed = rect;
        bed.set_top(rect.bottom() - 2.0 * f32::from(CORNER));
        painter.rect_filled(bed, CornerRadius::same(CORNER), colors().sea_deep);
        fill_water(&painter, &top, rect.bottom() - f32::from(CORNER));
        if !words.silent {
            zone_marks(&painter, rect, to_y);
        }
        painter.add(Shape::line(top, Stroke::new(2.0, colors().sea)));
        if active {
            let held = response.dragged() || response.hovered() || response.has_focus();
            let y = if words.silent {
                rect.top() + 14.0
            } else {
                to_y(depth)
            };
            voice_line(&painter, &self.levels, rect, y, held);
            let text = if words.silent {
                "Your words, too high to hear".to_owned()
            } else if self.at_journey_end && self.project.is_night() {
                format!("Your words in deep sleep, {depth:.0} dB under")
            } else if self.at_journey_end && self.project.journey.is_some() {
                format!("Your words at the end, {depth:.0} dB under")
            } else {
                format!("Your words, {depth:.0} dB under")
            };
            // Keep the label off the line and inside the water.
            let above = !words.silent && y > floor - 16.0;
            let (at, align) = if above {
                (y - 9.0, Align2::LEFT_BOTTOM)
            } else {
                (y + 9.0, Align2::LEFT_TOP)
            };
            let color = if words.silent {
                colors().coral
            } else {
                Color32::WHITE
            };
            let font = FontId::proportional(14.5);
            painter.text(pos2(rect.left() + 14.0, at), align, text, font, color);
        }
        let edge = if response.has_focus() {
            Stroke::new(2.0, colors().coral)
        } else {
            Stroke::new(1.0, colors().line)
        };
        painter.rect_stroke(rect, CornerRadius::same(CORNER), edge, StrokeKind::Inside);
    }
}

fn surface_line(levels: &VecDeque<Levels>, rect: Rect, surface: f32) -> Vec<Pos2> {
    const POINTS: usize = 110;
    (0..=POINTS)
        .map(|i| {
            let t = i as f32 / POINTS as f32;
            let x = rect.left() + rect.width() * t;
            // A resting swell, so the water never looks like a ruler line.
            let rest = (t * 21.0).sin() * 1.6 + (t * 47.0).sin() * 0.8;
            let lift = sample(levels, t, |l| l.background) * 200.0;
            pos2(x, surface - rest - lift.min(34.0))
        })
        .collect()
}

/// Newest on the right.
fn sample(levels: &VecDeque<Levels>, t: f32, pick: impl Fn(&Levels) -> f32) -> f32 {
    let at = t * (HISTORY - 1) as f32 - (HISTORY as f32 - levels.len() as f32);
    if at < 0.0 {
        return 0.0;
    }
    let i = at as usize;
    let read = |i: usize| levels.get(i).or(levels.back()).map_or(0.0, &pick);
    read(i) + (read(i + 1) - read(i)) * at.fract()
}

fn fill_water(painter: &Painter, top: &[Pos2], bottom: f32) {
    let mut mesh = Mesh::default();
    let (light, middle) = (colors().water, colors().water_middle);
    for point in top {
        let half = (point.y + bottom) / 2.0;
        mesh.colored_vertex(*point, light);
        mesh.colored_vertex(pos2(point.x, half), middle);
        mesh.colored_vertex(pos2(point.x, bottom), colors().sea_deep);
    }
    for i in 0..top.len().saturating_sub(1) as u32 {
        let (l, r) = (i * 3, i * 3 + 3);
        for row in 0..2 {
            mesh.add_triangle(l + row, r + row, l + row + 1);
            mesh.add_triangle(r + row, r + row + 1, l + row + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn zone_marks(painter: &Painter, rect: Rect, to_y: impl Fn(f32) -> f32) {
    let right = rect.right() - 12.0;
    let zones = [
        (0.0, CLEAR_UNTIL, "Clear"),
        (CLEAR_UNTIL, HIDDEN_FROM, "Faint"),
        (HIDDEN_FROM, MAX_DEPTH_DB, "Hidden"),
    ];
    for (from, to, name) in zones {
        let middle = (to_y(from) + to_y(to)) / 2.0;
        let font = FontId::proportional(13.0);
        let color = Color32::from_white_alpha(205);
        painter.text(pos2(right, middle), Align2::RIGHT_CENTER, name, font, color);
        if from > 0.0 {
            let line = Stroke::new(1.0, Color32::from_white_alpha(60));
            painter.hline(right - 52.0..=right, to_y(from), line);
        }
    }
}

fn voice_line(painter: &Painter, levels: &VecDeque<Levels>, rect: Rect, y: f32, held: bool) {
    const POINTS: usize = 240;
    let (left, right) = (rect.left() + 14.0, rect.right() - 74.0);
    let loudest = levels.iter().fold(1e-5f32, |m, l| m.max(l.voice));
    let points: Vec<Pos2> = (0..=POINTS)
        .map(|i| {
            let t = i as f32 / POINTS as f32;
            let speech = sample(levels, t, |l| l.voice) / loudest;
            let wiggle = (i as f32 * 2.4).sin() * speech * 6.0;
            pos2(left + (right - left) * t, y + wiggle)
        })
        .collect();
    let width = if held { 3.0 } else { 2.0 };
    painter.add(Shape::line(
        points,
        Stroke::new(width, colors().coral_bright),
    ));
    let grip = if held { 7.5 } else { 6.0 };
    painter.circle_filled(pos2(right, y), grip, colors().coral_bright);
    painter.circle_stroke(pos2(right, y), grip, super::stage::hairline());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deeper_is_never_described_as_louder() {
        let names: Vec<_> = (0..=40).map(|db| describe(db as f32).0).collect();
        assert_eq!(names[0], "Clear");
        assert_eq!(names[18], "Hidden");
        assert_eq!(names.windows(2).filter(|n| n[0] != n[1]).count(), 2);
    }

    #[test]
    fn meter_history_is_safe_at_any_length() {
        let mut levels = VecDeque::new();
        for n in 0..HISTORY + 5 {
            for t in [0.0, 0.5, 0.999, 1.0] {
                assert!(sample(&levels, t, |l| l.voice).is_finite());
            }
            if n < HISTORY {
                levels.push_back(Levels {
                    background: 0.1,
                    voice: 0.1,
                });
            }
        }
        assert!((sample(&levels, 1.0, |l| l.voice) - 0.1).abs() < 1e-6);
    }
}

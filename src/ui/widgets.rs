//! The controls this app has that egui does not.

use super::theme::*;
use crate::model::{MAX_HZ, MIN_HZ, TONE_PRESETS};
use eframe::egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, EventFilter, FontId, Key, Layout,
    Rect, Response, RichText, Role, Sense, Shape, Slider, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};
use std::ops::RangeInclusive;

/// A row of choices where exactly one is on.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    let gap = 4.0;
    let width = (ui.available_width() - gap * (options.len() as f32 - 1.0)) / options.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.spacing_mut().button_padding.x = 4.0;
        for (option, label) in options {
            let on = value == option;
            let text = RichText::new(*label).color(if on { colors().on_sea } else { colors().ink });
            let fill = if on { colors().sea } else { colors().well };
            let button = Button::new(text)
                .fill(fill)
                .selected(on)
                .stroke(Stroke::new(
                    1.0,
                    if on { colors().sea } else { colors().line },
                ))
                .min_size(vec2(width, 30.0));
            ui.scope(|ui| {
                ui.visuals_mut().selection.bg_fill = colors().sea;
                if ui.add(button).clicked() {
                    *value = *option;
                }
            });
        }
    });
}

/// Name on the left, slider in the middle, value on the right.
pub fn slider_row(
    ui: &mut Ui,
    name: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    show: impl Fn(f32) -> String,
) -> Response {
    ui.horizontal(|ui| {
        let label = row_label(ui, name);
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(60.0);
        ui.visuals_mut().selection.bg_fill = colors().sea;
        let response = ui
            .add(Slider::new(value, range).show_value(false))
            .labelled_by(label.id);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(show(*value)).color(colors().ink));
        });
        response
    })
    .inner
}

/// 432 rather than 432.0, but 40.5 stays 40.5.
pub fn short_number(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    format!("{rounded}")
}

/// A label as wide as the ones beside sliders, so rows line up.
pub fn row_label(ui: &mut Ui, name: &str) -> Response {
    let size = vec2(96.0, 26.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(size.x);
        ui.label(RichText::new(name).color(colors().soft))
    })
    .inner
}

pub fn percent(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

/// The one button that matters most in its place.
pub fn strong_button(text: &str) -> Button<'static> {
    Button::new(RichText::new(text.to_owned()).color(colors().on_sea))
        .fill(colors().strong)
        .stroke(Stroke::new(1.0, colors().strong))
        .min_size(vec2(0.0, 32.0))
}

/// While this has the focus, arrow keys change it instead of moving on.
pub fn keep_arrows(ui: &Ui, response: &Response) {
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
}

/// A tile that is its own volume slider: click to switch the sound on or off,
/// drag sideways to set how loud. Returns the new volume when it changed;
/// zero means off.
pub fn sound_tile(ui: &mut Ui, name: &str, volume: f32, width: f32) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 42.0), Sense::click_and_drag());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let mut wanted = None;
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        wanted = Some(((pointer.x - rect.left()) / rect.width()).clamp(0.02, 1.0));
    } else if response.clicked() {
        wanted = Some(if volume > 0.0 { 0.0 } else { 0.6 });
    }
    keep_arrows(ui, &response);
    if response.has_focus() {
        let step = ui.input(|i| {
            f32::from(i.num_presses(Key::ArrowRight) as u8)
                - f32::from(i.num_presses(Key::ArrowLeft) as u8)
        });
        if step != 0.0 {
            wanted = Some((volume + step * 0.05).clamp(0.0, 1.0));
        }
    }
    let shown = wanted.unwrap_or(volume);
    response.widget_info(|| WidgetInfo::slider(true, f64::from(shown), name));
    let round = CornerRadius::same(ROUND);
    let painter = ui.painter_at(rect.expand(3.0));
    painter.rect_filled(rect, round, colors().well);
    if shown > 0.0 {
        let mut filled = rect;
        filled.set_width(rect.width() * shown);
        painter
            .with_clip_rect(filled)
            .rect_filled(rect, round, colors().sea_pale);
        painter.vline(
            filled.right() - 1.0,
            rect.y_range().shrink(9.0),
            Stroke::new(2.0, colors().sea),
        );
    }
    let edge = if response.hovered() || response.has_focus() {
        Stroke::new(1.5, colors().sea)
    } else {
        Stroke::new(1.0, colors().line)
    };
    painter.rect_stroke(rect, round, edge, StrokeKind::Inside);
    let text = if shown > 0.0 {
        colors().ink
    } else {
        colors().soft
    };
    let font = FontId::proportional(14.5);
    let clipped = painter.with_clip_rect(rect.shrink2(vec2(10.0, 0.0)));
    clipped.text(
        rect.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        font,
        text,
    );
    if shown > 0.0 && (response.hovered() || response.has_focus()) {
        painter.text(
            rect.right_center() - vec2(10.0, 0.0),
            Align2::RIGHT_CENTER,
            percent(shown),
            FontId::proportional(13.0),
            colors().soft,
        );
    }
    wanted
}

fn hz_to_x(hz: f32, rect: Rect) -> f32 {
    let t = (hz / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln();
    rect.left() + rect.width() * t.clamp(0.0, 1.0)
}

/// A ruler from 20 to 2000 Hz. The long ticks are the well-known tones, and
/// clicking near one lands exactly on it.
pub fn pitch_ruler(ui: &mut Ui, hz: &mut f32) {
    let size = vec2(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    let track = rect.shrink2(vec2(6.0, 0.0));
    if let Some(pointer) = response.interact_pointer_pos() {
        let near = TONE_PRESETS
            .iter()
            .map(|(preset, _)| (*preset, (hz_to_x(*preset, track) - pointer.x).abs()))
            .min_by(|one, two| one.1.total_cmp(&two.1));
        *hz = match near {
            Some((preset, distance)) if distance < 4.0 => preset,
            _ => {
                let t = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
                (MIN_HZ * (MAX_HZ / MIN_HZ).powf(t)).round()
            }
        };
    }
    keep_arrows(ui, &response);
    if response.has_focus() {
        let step = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32
        });
        *hz = (*hz + step).clamp(MIN_HZ, MAX_HZ);
    }
    response.widget_info(|| WidgetInfo::slider(true, f64::from(*hz), "Frequency in hertz"));
    let painter = ui.painter_at(rect);
    let base = rect.bottom() - 6.0;
    painter.hline(track.x_range(), base, Stroke::new(1.0, colors().soft));
    for hundred in (20..100).step_by(10).chain((100..=2_000).step_by(100)) {
        let x = hz_to_x(hundred as f32, track);
        painter.vline(x, base - 5.0..=base, Stroke::new(1.0, colors().line));
    }
    for (preset, _) in TONE_PRESETS {
        let x = hz_to_x(*preset, track);
        painter.vline(x, base - 12.0..=base, Stroke::new(1.5, colors().sea));
    }
    let x = hz_to_x(*hz, track);
    let strong = if response.hovered() || response.has_focus() {
        2.5
    } else {
        2.0
    };
    painter.vline(
        x,
        rect.top() + 6.0..=base,
        Stroke::new(strong, colors().ink),
    );
    painter.circle_filled(pos2(x, rect.top() + 7.0), 5.0, colors().ink);
}

/// A small square button with a drawn cross.
pub fn remove_button(ui: &mut Ui, what: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let response = response.on_hover_text(what);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, what));
    let color = if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), colors().coral_pale);
        colors().coral
    } else {
        colors().soft
    };
    let c = rect.center();
    let stroke = Stroke::new(1.6, color);
    ui.painter()
        .line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
    ui.painter()
        .line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
    response.clicked()
}

/// A moon by day, a sun by night: what a click brings.
pub fn night_button(ui: &mut Ui, night: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let name = if night { "Day look" } else { "Night look" };
    let response = response.on_hover_text(name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter_at(rect);
    if lit {
        painter.rect_filled(rect, CornerRadius::same(ROUND), colors().sea_pale);
    }
    let (c, ink) = (rect.center(), colors().ink);
    if night {
        painter.circle_filled(c, 4.5, ink);
        for i in 0..8 {
            let way = eframe::egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
            painter.line_segment([c + way * 7.5, c + way * 10.5], Stroke::new(1.8, ink));
        }
    } else {
        let behind = if lit {
            colors().sea_pale
        } else {
            colors().mist
        };
        painter.circle_filled(c, 8.5, ink);
        painter.circle_filled(c + vec2(4.5, -3.0), 7.5, behind);
    }
    response
}

/// A menu that opens from a small underlined word instead of a button.
pub fn link_menu(ui: &mut Ui, text: &str, on: bool, hint: &str, add: impl FnOnce(&mut Ui)) {
    let color = if on { colors().sea } else { colors().soft };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(0.0, 1.0);
        let looks = &mut ui.visuals_mut().widgets;
        for look in [&mut looks.inactive, &mut looks.hovered, &mut looks.active] {
            look.weak_bg_fill = Color32::TRANSPARENT;
            look.bg_stroke = Stroke::NONE;
        }
        let text = RichText::new(text).size(13.0).color(color).underline();
        let menu = ui.menu_button(text, |ui| {
            // Not the plain look of the button that opened this.
            ui.set_style(ui.ctx().global_style());
            add(ui);
        });
        menu.response.on_hover_text(hint);
    });
}

pub fn play_button(ui: &mut Ui, playing: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::click());
    let name = if playing { "Stop" } else { "Play" };
    let response = response.on_hover_text(format!("{name} (Space)"));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let fill = if response.hovered() {
        colors().sea
    } else {
        colors().strong
    };
    let c = rect.center();
    let painter = ui.painter();
    painter.circle_filled(c, 25.0, fill);
    if response.has_focus() {
        painter.circle_stroke(c, 25.5, Stroke::new(2.0, colors().sea));
    }
    if playing {
        let square = Rect::from_center_size(c, vec2(15.0, 15.0));
        painter.rect_filled(square, CornerRadius::same(2), colors().on_sea);
    } else {
        let points = vec![
            c + vec2(-5.5, -9.0),
            c + vec2(-5.5, 9.0),
            c + vec2(9.5, 0.0),
        ];
        painter.add(Shape::convex_polygon(points, colors().on_sea, Stroke::NONE));
    }
    response
}

/// Four stripes showing a palette.
pub fn swatch(ui: &mut Ui, name: &str, stripes: &[[u8; 3]; 4], on: bool, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let response = response
        .on_hover_text(name)
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    let inner = rect.shrink(3.0);
    for (i, [r, g, b]) in stripes.iter().enumerate() {
        let left = inner.left() + inner.width() * i as f32 / 4.0;
        let stripe = Rect::from_min_size(
            pos2(left, inner.top()),
            vec2(inner.width() / 4.0, inner.height()),
        );
        let round = match i {
            0 => CornerRadius {
                nw: 5,
                sw: 5,
                ne: 0,
                se: 0,
            },
            3 => CornerRadius {
                nw: 0,
                sw: 0,
                ne: 5,
                se: 5,
            },
            _ => CornerRadius::ZERO,
        };
        ui.painter()
            .rect_filled(stripe, round, Color32::from_rgb(*r, *g, *b));
    }
    let edge = match (on, response.hovered() || response.has_focus()) {
        (true, _) => Stroke::new(2.0, colors().ink),
        (false, true) => Stroke::new(1.5, colors().sea),
        (false, false) => Stroke::NONE,
    };
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(ROUND), edge, StrokeKind::Inside);
    response.clicked()
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_naturally() {
        assert_eq!(clock(0.4), "0:00");
        assert_eq!(clock(75.0), "1:15");
        assert_eq!(clock(36_000.0), "10:00:00");
        assert_eq!(clock(-3.0), "0:00");
    }
}

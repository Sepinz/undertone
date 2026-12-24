//! Colours, type and widget shapes. Sea colours belong to the background
//! sound, coral belongs to the voice, everywhere in the app.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    RichText, Shadow, Stroke, TextStyle, vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

pub const MIST: Color32 = Color32::from_rgb(217, 228, 224);
pub const SHELL: Color32 = Color32::from_rgb(243, 246, 242);
pub const WELL: Color32 = Color32::from_rgb(228, 235, 231);
pub const LINE: Color32 = Color32::from_rgb(196, 210, 205);
pub const INK: Color32 = Color32::from_rgb(14, 44, 46);
pub const SOFT: Color32 = Color32::from_rgb(70, 97, 95);
pub const SEA: Color32 = Color32::from_rgb(26, 104, 110);
pub const SEA_PALE: Color32 = Color32::from_rgb(178, 208, 203);
pub const SEA_DEEP: Color32 = Color32::from_rgb(9, 40, 48);
pub const CORAL: Color32 = Color32::from_rgb(183, 64, 36);
pub const CORAL_BRIGHT: Color32 = Color32::from_rgb(255, 138, 101);
pub const CORAL_PALE: Color32 = Color32::from_rgb(244, 214, 202);

pub const ROUND: u8 = 7;

/// Big numbers and headings.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn heading(text: &str) -> RichText {
    RichText::new(text).font(display(17.0)).color(INK)
}

pub fn soft(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(SOFT)
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.set_fonts(fonts());
    ctx.global_style_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, display(20.0)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Small, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 8.0);
        spacing.button_padding = vec2(12.0, 6.0);
        spacing.interact_size = vec2(32.0, 30.0);
        spacing.slider_rail_height = 5.0;
        spacing.icon_width = 18.0;
        spacing.menu_margin = Margin::same(8);
        paint_visuals(&mut style.visuals);
    });
}

fn paint_visuals(v: &mut egui::Visuals) {
    let round = CornerRadius::same(ROUND);
    v.panel_fill = MIST;
    v.window_fill = SHELL;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(9);
    v.window_shadow = Shadow {
        offset: [0, 10],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(46),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(34),
    };
    v.extreme_bg_color = WELL;
    v.faint_bg_color = WELL;
    v.slider_trailing_fill = true;
    v.selection.bg_fill = SEA_PALE;
    v.selection.stroke = Stroke::new(1.5, SEA);
    v.hyperlink_color = SEA;
    v.error_fg_color = CORAL;
    v.warn_fg_color = CORAL;
    let paint = |w: &mut egui::style::WidgetVisuals, fill, line, text| {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke = Stroke::new(1.5, text);
        w.corner_radius = round;
        w.expansion = 0.0;
    };
    paint(&mut v.widgets.noninteractive, SHELL, LINE, INK);
    paint(&mut v.widgets.inactive, WELL, LINE, INK);
    paint(&mut v.widgets.hovered, SEA_PALE, SEA, INK);
    paint(&mut v.widgets.active, SEA, SEA, SHELL);
    paint(&mut v.widgets.open, SEA_PALE, SEA, INK);
    v.widgets.noninteractive.fg_stroke.width = 1.0;
}

fn fonts() -> FontDefinitions {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let folder = PathBuf::from(windows).join("Fonts");
    let mut fonts = FontDefinitions::default();
    let backup = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut add = |family: FontFamily, name: &str, file: &str, lower: f32| {
        let mut chain = backup.clone();
        if let Ok(bytes) = std::fs::read(folder.join(file)) {
            let data = FontData::from_owned(bytes).tweak(FontTweak {
                y_offset_factor: lower,
                ..Default::default()
            });
            fonts.font_data.insert(name.into(), Arc::new(data));
            chain.insert(0, name.into());
        }
        fonts.families.insert(family, chain);
    };
    add(FontFamily::Proportional, "segoe", "segoeui.ttf", 0.0);
    add(
        FontFamily::Name("display".into()),
        "bahnschrift",
        "bahnschrift.ttf",
        // Its letters sit high in their line.
        0.07,
    );
    fonts
}

/// Blends two colours; `t` runs from 0 to 1.
pub fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    from.lerp_to_gamma(to, t.clamp(0.0, 1.0))
}

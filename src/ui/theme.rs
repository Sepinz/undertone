//! Colours, type and widget shapes. Sea colours belong to the background
//! sound, coral belongs to the voice, everywhere in the app.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    RichText, Shadow, Stroke, TextStyle, vec2,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

/// Readable on the dark area behind the picture, day and night.
pub const ON_DARK_CORAL: Color32 = Color32::from_rgb(244, 214, 202);

pub struct Colors {
    pub mist: Color32,
    pub shell: Color32,
    pub well: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub soft: Color32,
    pub sea: Color32,
    pub sea_pale: Color32,
    pub sea_deep: Color32,
    /// The water from its surface down to halfway. The floor is `sea_deep`.
    pub water: Color32,
    pub water_middle: Color32,
    /// The main button in its place, and what is written on it.
    pub strong: Color32,
    pub on_sea: Color32,
    pub coral: Color32,
    pub coral_bright: Color32,
    pub coral_pale: Color32,
}

const DAY: Colors = Colors {
    mist: Color32::from_rgb(217, 228, 224),
    shell: Color32::from_rgb(243, 246, 242),
    well: Color32::from_rgb(228, 235, 231),
    line: Color32::from_rgb(196, 210, 205),
    ink: Color32::from_rgb(14, 44, 46),
    soft: Color32::from_rgb(70, 97, 95),
    sea: Color32::from_rgb(26, 104, 110),
    sea_pale: Color32::from_rgb(178, 208, 203),
    sea_deep: Color32::from_rgb(9, 40, 48),
    water: Color32::from_rgb(64, 130, 133),
    water_middle: Color32::from_rgb(18, 75, 82),
    strong: Color32::from_rgb(14, 44, 46),
    on_sea: Color32::from_rgb(243, 246, 242),
    coral: Color32::from_rgb(172, 57, 31),
    coral_bright: Color32::from_rgb(255, 138, 101),
    coral_pale: Color32::from_rgb(244, 214, 202),
};

/// Dim enough for a dark bedroom, with text that still reads easily.
const NIGHT: Colors = Colors {
    mist: Color32::from_rgb(10, 18, 21),
    shell: Color32::from_rgb(17, 28, 31),
    well: Color32::from_rgb(24, 37, 40),
    line: Color32::from_rgb(42, 60, 62),
    ink: Color32::from_rgb(196, 206, 199),
    soft: Color32::from_rgb(133, 151, 147),
    sea: Color32::from_rgb(94, 154, 149),
    sea_pale: Color32::from_rgb(35, 68, 70),
    sea_deep: Color32::from_rgb(5, 13, 17),
    water: Color32::from_rgb(33, 73, 78),
    water_middle: Color32::from_rgb(16, 42, 49),
    strong: Color32::from_rgb(94, 154, 149),
    on_sea: Color32::from_rgb(8, 20, 24),
    coral: Color32::from_rgb(222, 124, 95),
    coral_bright: Color32::from_rgb(222, 124, 95),
    coral_pale: Color32::from_rgb(72, 38, 30),
};

thread_local! {
    /// Everything is drawn on the window's own thread.
    static AT_NIGHT: Cell<bool> = const { Cell::new(false) };
}

/// The colours in use right now.
pub fn colors() -> &'static Colors {
    if AT_NIGHT.get() { &NIGHT } else { &DAY }
}

/// Switches between the day and the night look.
pub fn set_night(ctx: &egui::Context, night: bool) {
    AT_NIGHT.set(night);
    ctx.global_style_mut(|style| paint_visuals(&mut style.visuals));
}

pub const ROUND: u8 = 7;

/// Big numbers and headings.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn heading(text: &str) -> RichText {
    RichText::new(text).font(display(17.0)).color(colors().ink)
}

pub fn soft(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(colors().soft)
}

pub fn apply(ctx: &egui::Context) {
    // One set of shapes. The colours follow `set_night`, not Windows.
    ctx.set_theme(egui::Theme::Light);
    AT_NIGHT.set(false);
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
    v.panel_fill = colors().mist;
    v.window_fill = colors().shell;
    v.window_stroke = Stroke::new(1.0, colors().line);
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
    v.text_cursor.stroke.color = colors().ink;
    v.extreme_bg_color = colors().well;
    v.faint_bg_color = colors().well;
    v.slider_trailing_fill = true;
    v.selection.bg_fill = colors().sea_pale;
    v.selection.stroke = Stroke::new(1.5, colors().sea);
    v.hyperlink_color = colors().sea;
    v.error_fg_color = colors().coral;
    v.warn_fg_color = colors().coral;
    let paint = |w: &mut egui::style::WidgetVisuals, fill, line, text| {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke = Stroke::new(1.5, text);
        w.corner_radius = round;
        w.expansion = 0.0;
    };
    paint(
        &mut v.widgets.noninteractive,
        colors().shell,
        colors().line,
        colors().ink,
    );
    paint(
        &mut v.widgets.inactive,
        colors().well,
        colors().line,
        colors().ink,
    );
    paint(
        &mut v.widgets.hovered,
        colors().sea_pale,
        colors().sea,
        colors().ink,
    );
    paint(
        &mut v.widgets.active,
        colors().sea,
        colors().sea,
        colors().on_sea,
    );
    paint(
        &mut v.widgets.open,
        colors().sea_pale,
        colors().sea,
        colors().ink,
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    /// How well one colour reads on another (WCAG). 4.5 is enough for text.
    fn contrast(one: Color32, two: Color32) -> f32 {
        let light = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (one, two) = (light(one), light(two));
        one.max(two) / one.min(two)
    }

    #[test]
    fn everything_can_be_read_by_day_and_by_night() {
        for c in [DAY, NIGHT] {
            for (text, behind) in [
                (c.ink, c.mist),
                (c.ink, c.shell),
                (c.ink, c.well),
                (c.ink, c.sea_pale),
                (c.soft, c.mist),
                (c.soft, c.shell),
                (c.on_sea, c.sea),
                (c.on_sea, c.strong),
                (c.on_sea, c.coral),
                (c.coral, c.mist),
                (ON_DARK_CORAL, c.sea_deep),
            ] {
                let read = contrast(text, behind);
                assert!(read >= 4.5, "{text:?} on {behind:?}: {read}");
            }
        }
    }
}

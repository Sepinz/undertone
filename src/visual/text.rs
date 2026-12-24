//! Turns a line of text into a soft mask that can be laid over any picture.

use ab_glyph::{Font, FontVec, Glyph, PxScale, ScaleFont, point};
use std::path::PathBuf;

/// Tried in order for every character the main font does not have.
const FALLBACKS: &[(&str, u32)] = &[
    ("seguisym.ttf", 0),
    ("msyh.ttc", 0),
    ("msgothic.ttc", 0),
    ("malgun.ttf", 0),
    ("Nirmala.ttc", 0),
    ("LeelawUI.ttf", 0),
];

pub struct Fonts {
    loaded: Vec<FontVec>,
    next_fallback: usize,
}

fn system_font(file: &str, index: u32) -> Option<FontVec> {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let path = PathBuf::from(windows).join("Fonts").join(file);
    FontVec::try_from_vec_and_index(std::fs::read(path).ok()?, index).ok()
}

impl Fonts {
    /// Segoe UI from Windows, or the font that ships inside the app.
    pub fn load() -> Option<Self> {
        let main = system_font("segoeui.ttf", 0).or_else(|| {
            let fonts = eframe::egui::FontDefinitions::default();
            let bytes = (*fonts.font_data.values().next()?.font).as_ref().to_vec();
            FontVec::try_from_vec(bytes).ok()
        })?;
        Some(Self {
            loaded: vec![main],
            next_fallback: 0,
        })
    }

    /// Big fonts for other scripts are only opened once a line needs them.
    fn font_for(&mut self, c: char) -> usize {
        loop {
            if let Some(i) = self.loaded.iter().position(|f| f.glyph_id(c).0 != 0) {
                return i;
            }
            let Some((file, index)) = FALLBACKS.get(self.next_fallback) else {
                return 0;
            };
            self.next_fallback += 1;
            self.loaded.extend(system_font(file, *index));
        }
    }
}

/// Coverage of a block of text, with a soft shadow around it.
pub struct TextMask {
    pub width: usize,
    pub height: usize,
    pub ink: Vec<u8>,
    pub shadow: Vec<u8>,
}

struct Line {
    glyphs: Vec<(usize, Glyph)>,
    width: f32,
}

pub fn draw_text(fonts: &mut Fonts, text: &str, size: f32, max_width: f32) -> TextMask {
    let lines = layout(fonts, text, size, max_width);
    let line_height = size * 1.3;
    let pad = (size * 0.45).ceil();
    let widest = lines.iter().fold(0.0f32, |w, l| w.max(l.width));
    let width = (widest + pad * 2.0).ceil().max(1.0) as usize;
    let height = (line_height * lines.len() as f32 + pad * 2.0)
        .ceil()
        .max(1.0) as usize;
    let mut ink = vec![0u8; width * height];
    for (row, line) in lines.iter().enumerate() {
        let left = pad + (widest - line.width) / 2.0;
        let baseline = pad + line_height * row as f32 + size;
        for (font, glyph) in &line.glyphs {
            let mut glyph = glyph.clone();
            glyph.position = point(glyph.position.x + left, baseline);
            let Some(outline) = fonts.loaded[*font].outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|x, y, cover| {
                let x = bounds.min.x as i32 + x as i32;
                let y = bounds.min.y as i32 + y as i32;
                if (0..width as i32).contains(&x) && (0..height as i32).contains(&y) {
                    let pixel = &mut ink[y as usize * width + x as usize];
                    *pixel = (*pixel).max((cover * 255.0) as u8);
                }
            });
        }
    }
    let shadow = blur(&ink, width, height, (size * 0.14) as usize + 1);
    TextMask {
        width,
        height,
        ink,
        shadow,
    }
}

fn layout(fonts: &mut Fonts, text: &str, size: f32, max_width: f32) -> Vec<Line> {
    let mut lines: Vec<String> = vec![String::new()];
    for word in text.split_whitespace() {
        let current = lines.last_mut().expect("starts with one line");
        let joined = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        if current.is_empty() || place(fonts, &joined, size).width <= max_width {
            *current = joined;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
        .iter()
        .map(|line| {
            let placed = place(fonts, line, size);
            // One very long word: shrink it instead of running off the picture.
            if placed.width > max_width {
                place(fonts, line, size * max_width / placed.width)
            } else {
                placed
            }
        })
        .collect()
}

fn place(fonts: &mut Fonts, text: &str, size: f32) -> Line {
    let scale = PxScale::from(size);
    let mut x = 0.0;
    let mut previous = None;
    let mut glyphs = Vec::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        let index = fonts.font_for(c);
        let font = fonts.loaded[index].as_scaled(scale);
        let id = font.glyph_id(c);
        if let Some((old_index, old_id)) = previous
            && old_index == index
        {
            x += font.kern(old_id, id);
        }
        glyphs.push((index, id.with_scale_and_position(scale, point(x, 0.0))));
        x += font.h_advance(id);
        previous = Some((index, id));
    }
    Line { glyphs, width: x }
}

/// Two passes of a box blur, each direction.
fn blur(source: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    let mut current = source.to_vec();
    for _ in 0..2 {
        current = blur_rows(&current, width, height, radius);
        current = blur_rows(&current, height, width, radius);
    }
    current
}

/// Blurs along rows and returns the picture turned on its side.
fn blur_rows(source: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    let mut out = vec![0u8; source.len()];
    let span = (radius * 2 + 1) as u32;
    for y in 0..height {
        let row = &source[y * width..(y + 1) * width];
        let mut sum: u32 = row.iter().take(radius).map(|v| u32::from(*v)).sum();
        for x in 0..width {
            sum += row.get(x + radius).map_or(0, |v| u32::from(*v));
            out[x * height + y] = (sum / span) as u8;
            if x >= radius {
                sum -= u32::from(row[x - radius]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_words_in_many_scripts() {
        let mut fonts = Fonts::load().unwrap();
        for text in [
            "I am calm",
            "Jeg er på vei",
            "我很平静",
            "落ち着く",
            "나는 차분하다",
        ] {
            let mask = draw_text(&mut fonts, text, 48.0, 800.0);
            assert!(mask.ink.iter().any(|v| *v > 200), "{text} is blank");
            assert_eq!(mask.ink.len(), mask.width * mask.height);
            assert_eq!(mask.shadow.len(), mask.ink.len());
        }
    }

    #[test]
    fn long_text_wraps_and_long_words_shrink() {
        let mut fonts = Fonts::load().unwrap();
        let wrapped = draw_text(&mut fonts, &"calm and steady ".repeat(20), 40.0, 500.0);
        assert!(wrapped.width <= 500 + 40 && wrapped.height > 300);
        let word = draw_text(&mut fonts, &"a".repeat(400), 40.0, 500.0);
        assert!(word.width <= 540);
    }

    #[test]
    fn blank_and_strange_text_is_harmless() {
        let mut fonts = Fonts::load().unwrap();
        for text in ["", "   ", "\u{0}\u{7}", "\u{10FFFF}", "🌊"] {
            draw_text(&mut fonts, text, 30.0, 300.0);
        }
    }
}

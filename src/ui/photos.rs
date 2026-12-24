//! "My movie" on the Picture tab: the user's photos, small and in order.

use super::theme::*;
use super::widgets::slider_row;
use super::{Action, App};
use crate::model::{Backdrop, MAX_PHOTO_SECONDS, MAX_PHOTOS, MIN_PHOTO_SECONDS, Picture, TextMode};
use crate::visual::{photos::load_cover, show};
use eframe::egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, CursorIcon, FontId, Popup, Rect, Response,
    Role, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo,
    epaint::RectShape, pos2, vec2,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const PER_ROW: usize = 4;
const THUMB: (u32, u32) = (168, 112);

type Opened = (PathBuf, Option<ColorImage>);

/// Small copies of the photos, opened on their own thread.
pub struct Thumbs {
    ask: Sender<PathBuf>,
    done: Receiver<Opened>,
    /// Nothing inside means on its way, or not readable.
    known: HashMap<PathBuf, Option<TextureHandle>>,
}

impl Thumbs {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<PathBuf>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            while let Ok(path) = asked.recv() {
                let small = small_copy(&path);
                if tell.send((path, small)).is_err() {
                    return;
                }
                wake();
            }
        });
        Self {
            ask,
            done,
            known: HashMap::new(),
        }
    }

    /// Takes in what is ready and forgets photos that are no longer used.
    fn update(&mut self, ctx: &Context, photos: &[PathBuf]) {
        self.known.retain(|path, _| photos.contains(path));
        for (path, small) in self.done.try_iter() {
            if let (Some(slot), Some(small)) = (self.known.get_mut(&path), small) {
                *slot = Some(ctx.load_texture("photo", small, TextureOptions::LINEAR));
            }
        }
        for path in photos {
            if !self.known.contains_key(path) {
                self.known.insert(path.clone(), None);
                // Without its thread, the photos are only named.
                let _ = self.ask.send(path.clone());
            }
        }
    }

    fn get(&self, path: &Path) -> Option<&TextureHandle> {
        self.known.get(path)?.as_ref()
    }
}

fn small_copy(path: &Path) -> Option<ColorImage> {
    let small = load_cover(path, THUMB.0, THUMB.1).ok()?;
    let size = [small.width() as usize, small.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, small.as_raw()))
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Earlier(usize),
    Later(usize),
    Remove(usize),
}

fn changed(photos: &[PathBuf], change: Change) -> Vec<PathBuf> {
    let mut photos = photos.to_vec();
    match change {
        Change::Earlier(i) if (1..photos.len()).contains(&i) => photos.swap(i - 1, i),
        Change::Later(i) if i + 1 < photos.len() => photos.swap(i, i + 1),
        Change::Remove(i) if i < photos.len() => drop(photos.remove(i)),
        _ => {}
    }
    photos
}

/// The photos with new ones at the end, and how many did not fit.
fn joined(photos: &[PathBuf], new: Vec<PathBuf>) -> (Vec<PathBuf>, usize) {
    let all: Vec<PathBuf> = photos.iter().cloned().chain(new).collect();
    let left_out = all.len().saturating_sub(MAX_PHOTOS);
    (all.into_iter().take(MAX_PHOTOS).collect(), left_out)
}

impl App {
    pub(super) fn add_photos(&mut self, new: Vec<PathBuf>) {
        if new.is_empty() {
            return;
        }
        let picture = &mut self.project.picture;
        let (photos, left_out) = joined(&picture.photos, new);
        picture.photos = photos;
        picture.backdrop = Backdrop::Photos;
        if left_out > 0 {
            let text = format!("A movie holds {MAX_PHOTOS} photos. {left_out} were left out.");
            self.say(text, true);
        }
    }

    pub(super) fn movie_section(&mut self, ui: &mut Ui) {
        self.thumbs.update(ui.ctx(), &self.project.picture.photos);
        ui.add_space(4.0);
        if let Some(change) = self.photo_grid(ui) {
            let picture = &mut self.project.picture;
            picture.photos = changed(&picture.photos, change);
            if picture.photos.is_empty() {
                picture.backdrop = Backdrop::Drift;
            }
        }
        ui.add_space(4.0);
        slider_row(
            ui,
            "Each photo",
            &mut self.project.picture.photo_seconds,
            MIN_PHOTO_SECONDS..=MAX_PHOTO_SECONDS,
            |v| format!("{v:.1} s"),
        );
        ui.checkbox(
            &mut self.project.picture.framed,
            "Kaleidoscope before and after",
        )
        .on_hover_text("A calm start to sink into, then your photos, then a calm end.");
        if let Some(note) = self.movie_note() {
            ui.label(soft(note));
        }
        if ui
            .button("Add a song…")
            .on_hover_text("It plays under your movie. You can change its volume on the Sound tab.")
            .clicked()
        {
            self.action = Some(Action::PickSound);
        }
    }

    /// When the photos show, or that they do not all fit.
    fn movie_note(&self) -> Option<String> {
        let picture = &self.project.picture;
        let total = self.project.picture_frames();
        let lines = if self.project.words.enabled {
            self.project.words.lines().len()
        } else {
            0
        };
        let begins = if show::is_framed(picture) {
            show::photos_begin_after(picture, lines, total)
        } else {
            0.0
        };
        let room = self.project.seconds() as f32 - 2.0 * begins;
        if !all_fit(picture, room) {
            return Some(format!(
                "Not every photo fits in {} minutes. Choose a longer time under Export, or \
                 less time for each photo.",
                (self.project.minutes * 10.0).round() / 10.0
            ));
        }
        (begins > 0.0).then(|| format!("Your photos begin after {}.", in_words(begins)))
    }

    fn photo_grid(&mut self, ui: &mut Ui) -> Option<Change> {
        let photos = &self.project.picture.photos;
        let gap = 8.0;
        let width = (ui.available_width() - gap * (PER_ROW - 1) as f32) / PER_ROW as f32;
        let size = vec2(
            width.floor(),
            (width * THUMB.1 as f32 / THUMB.0 as f32).floor(),
        );
        let mut change = None;
        for row in 0..photos.len() / PER_ROW + 1 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in row * PER_ROW..(row + 1) * PER_ROW {
                    if let Some(path) = photos.get(i) {
                        let tile = photo_tile(ui, i, path, self.thumbs.get(path), size);
                        change = photo_menu(&tile, i, photos.len()).or(change);
                    } else if i == photos.len() && add_tile(ui, size).clicked() {
                        self.action = Some(Action::PickPhotos);
                    }
                }
            });
        }
        change
    }
}

fn all_fit(picture: &Picture, room_seconds: f32) -> bool {
    picture.photo_seconds * picture.photos.len() as f32 <= room_seconds + 1.0
}

fn in_words(seconds: f32) -> String {
    let seconds = seconds.round() as u32;
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} seconds"),
        (1, 0) => "1 minute".to_owned(),
        (m, 0) => format!("{m} minutes"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// What a line on each photo means for the "Words on screen" part below.
pub fn follows_photos(picture: &Picture) -> bool {
    picture.backdrop == Backdrop::Photos && picture.text_mode == TextMode::Faint
}

fn edge(response: &Response) -> Stroke {
    if response.hovered() || response.has_focus() {
        Stroke::new(2.0, colors().sea)
    } else {
        Stroke::new(1.0, colors().sea_pale)
    }
}

fn photo_tile(
    ui: &mut Ui,
    i: usize,
    path: &Path,
    small: Option<&TextureHandle>,
    size: eframe::egui::Vec2,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let label = format!("Photo {}: {name}", i + 1);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    let round = CornerRadius::same(5);
    match small {
        Some(texture) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let photo = RectShape::filled(rect, round, Color32::WHITE);
            ui.painter()
                .add(Shape::Rect(photo.with_texture(texture.id(), uv)));
        }
        None => {
            ui.painter().rect_filled(rect, round, colors().sea_pale);
        }
    }
    ui.painter()
        .rect_stroke(rect, round, edge(&response), StrokeKind::Inside);
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn add_tile(ui: &mut Ui, size: eframe::egui::Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Add photos"));
    let edge = edge(&response);
    let round = CornerRadius::same(5);
    ui.painter()
        .rect_stroke(rect, round, edge, StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "+",
        FontId::proportional(24.0),
        colors().sea,
    );
    response
        .on_hover_text("Add photos")
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn photo_menu(tile: &Response, i: usize, count: usize) -> Option<Change> {
    let shown = Popup::menu(tile).show(|ui| {
        let choices = [
            (i > 0, "Move earlier", Change::Earlier(i)),
            (i + 1 < count, "Move later", Change::Later(i)),
            (true, "Remove", Change::Remove(i)),
        ];
        let chosen = choices
            .into_iter()
            .filter(|(possible, ..)| *possible)
            .filter(|(_, name, _)| ui.button(*name).clicked())
            .map(|(.., change)| change)
            .last();
        if chosen.is_some() {
            ui.close();
        }
        chosen
    });
    shown?.inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &str) -> Vec<PathBuf> {
        names
            .chars()
            .map(|c| PathBuf::from(c.to_string()))
            .collect()
    }

    #[test]
    fn photos_move_and_go() {
        let photos = paths("abc");
        assert_eq!(changed(&photos, Change::Earlier(2)), paths("acb"));
        assert_eq!(changed(&photos, Change::Later(0)), paths("bac"));
        assert_eq!(changed(&photos, Change::Remove(1)), paths("ac"));
        for impossible in [Change::Earlier(0), Change::Later(2), Change::Remove(3)] {
            assert_eq!(changed(&photos, impossible), photos);
        }
    }

    #[test]
    fn a_movie_does_not_grow_for_ever() {
        let many = vec![PathBuf::from("x"); MAX_PHOTOS];
        let (photos, left_out) = joined(&paths("ab"), many);
        assert_eq!((photos.len(), left_out), (MAX_PHOTOS, 2));
        assert_eq!(photos[..2], paths("ab"));
    }

    #[test]
    fn times_are_said_simply() {
        for (seconds, said) in [
            (44.6, "45 seconds"),
            (60.0, "1 minute"),
            (200.0, "3 min 20 s"),
        ] {
            assert_eq!(in_words(seconds), said);
        }
    }
}

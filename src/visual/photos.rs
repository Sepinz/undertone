//! Opens the user's pictures. A movie of many photos keeps only the ones on
//! screen in memory, and opens the next one ahead of time.

use super::backdrop::{self, Canvas, for_each_row};
use super::schedule::Slide;
use anyhow::{Context, Result, anyhow, ensure};
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::thread::JoinHandle;

/// Pictures larger than this in memory are refused.
const MOST_BYTES: u64 = 700 << 20;
/// Large photos need a lot of memory while they open, so they do that in turn.
static OPENING: Mutex<()> = Mutex::new(());
/// Below this visible part, a photo is shown whole instead of cropped.
const LEAST_VISIBLE: f64 = 0.62;
/// How much closer a photo comes, or goes, while it is on screen.
const ZOOM: f32 = 0.07;

fn my_turn() -> MutexGuard<'static, ()> {
    OPENING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The right way up: phones save photos sideways with a note on how to turn them.
fn open(path: &Path) -> Result<DynamicImage> {
    let unreadable = || format!("{} is not a picture this app can read", path.display());
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MOST_BYTES);
    let mut reader = ImageReader::open(path)
        .with_context(|| format!("Could not open {}", path.display()))?
        .with_guessed_format()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().with_context(unreadable)?;
    ensure!(
        decoder.total_bytes() <= MOST_BYTES,
        "{} is too large.",
        path.display()
    );
    let turned = decoder.orientation().with_context(unreadable)?;
    let mut picture = DynamicImage::from_decoder(decoder).with_context(unreadable)?;
    picture.apply_orientation(turned);
    Ok(picture)
}

/// Crops the middle so that it fills the size.
fn cover(picture: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    // Crop before scaling: a long thin picture would be enormous at full scale.
    let (from_w, from_h) = (picture.width(), picture.height());
    let scale = (f64::from(from_w) / f64::from(w)).min(f64::from(from_h) / f64::from(h));
    let cut = |side: u32, from: u32| ((f64::from(side) * scale) as u32).clamp(1, from);
    let (cut_w, cut_h) = (cut(w, from_w), cut(h, from_h));
    picture
        .crop_imm((from_w - cut_w) / 2, (from_h - cut_h) / 2, cut_w, cut_h)
        .resize_exact(w, h, FilterType::Triangle)
        .into_rgba8()
}

/// The whole photo, on a dark and blurry copy of itself.
fn whole(picture: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    let tiny = imageops::blur(&cover(picture, (w / 40).max(2), (h / 40).max(2)), 1.2);
    let mut page = imageops::resize(&tiny, w, h, FilterType::CatmullRom);
    for pixel in page.pixels_mut() {
        for value in &mut pixel.0[..3] {
            *value /= 2;
        }
    }
    let photo = picture.resize(w, h, FilterType::Triangle).into_rgba8();
    let (left, top) = ((w - photo.width()) / 2, (h - photo.height()) / 2);
    imageops::overlay(&mut page, &photo, left.into(), top.into());
    page
}

/// A little larger than the frame, so there is room to move.
fn with_margin(width: u32, height: u32) -> (u32, u32) {
    (width + width / 24, height + height / 24)
}

/// Opens a picture and crops it to fill the frame.
pub fn load_cover(path: &Path, width: u32, height: u32) -> Result<RgbaImage> {
    let _turn = my_turn();
    let (w, h) = with_margin(width, height);
    Ok(cover(&open(path)?, w, h))
}

/// Opens a photo to fill the frame, unless that would cut too much of it away.
fn load_photo(path: &Path, width: u32, height: u32) -> Result<RgbaImage> {
    let _turn = my_turn();
    let picture = open(path)?;
    let (w, h) = with_margin(width, height);
    let shape = |w: u32, h: u32| f64::from(w) / f64::from(h.max(1));
    let ratio = shape(picture.width(), picture.height()) / shape(w, h);
    Ok(if ratio.min(1.0 / ratio) < LEAST_VISIBLE {
        whole(&picture, w, h)
    } else {
        cover(&picture, w, h)
    })
}

pub struct Album {
    paths: Vec<PathBuf>,
    size: (u32, u32),
    ready: Vec<(usize, RgbaImage)>,
    coming: Option<(usize, JoinHandle<Result<RgbaImage>>)>,
    scratch: Vec<u8>,
}

impl Album {
    /// Looks at the start of every photo, so that a missing one is noticed now.
    pub fn new(paths: &[PathBuf], width: u32, height: u32) -> Result<Self> {
        ensure!(!paths.is_empty(), "Add some photos to start your movie.");
        for path in paths {
            ImageReader::open(path)
                .with_context(|| format!("Could not open {}", path.display()))?
                .with_guessed_format()?
                .into_dimensions()
                .with_context(|| {
                    format!("{} is not a picture this app can read", path.display())
                })?;
        }
        Ok(Self {
            paths: paths.to_vec(),
            size: (width, height),
            ready: Vec::new(),
            coming: None,
            scratch: Vec::new(),
        })
    }

    pub fn is_like(&self, other: &Self) -> bool {
        self.paths == other.paths && self.size == other.size
    }

    pub fn draw(&mut self, canvas: &mut Canvas, slide: Slide) -> Result<()> {
        self.prepare(slide)?;
        let find = |photo: usize| self.ready.iter().find(|(i, _)| *i == photo).map(|(_, p)| p);
        let current = find(slide.photo).context("That photo is gone.")?;
        backdrop::zoomed(canvas, current, zoom(slide.turn, slide.progress[0]));
        if slide.fade <= 0.0 {
            return Ok(());
        }
        let next = find(slide.next).context("That photo is gone.")?;
        self.scratch.resize(canvas.pixels.len(), 0);
        let mut over = Canvas {
            width: canvas.width,
            height: canvas.height,
            pixels: &mut self.scratch,
            light: [1.0; 3],
        };
        backdrop::zoomed(&mut over, next, zoom(slide.next_turn, slide.progress[1]));
        mix_in(canvas, &self.scratch, slide.fade);
        Ok(())
    }

    fn prepare(&mut self, slide: Slide) -> Result<()> {
        self.ready
            .retain(|(i, _)| [slide.photo, slide.next].contains(i));
        self.need(slide.photo)?;
        if slide.fade > 0.0 {
            return self.need(slide.next);
        }
        let known = self.ready.iter().any(|(i, _)| *i == slide.next)
            || self.coming.as_ref().is_some_and(|(i, _)| *i == slide.next);
        if !known {
            let (path, (w, h)) = (self.paths[slide.next].clone(), self.size);
            let work = std::thread::spawn(move || load_photo(&path, w, h));
            self.coming = Some((slide.next, work));
        }
        Ok(())
    }

    fn need(&mut self, photo: usize) -> Result<()> {
        if self.ready.iter().any(|(i, _)| *i == photo) {
            return Ok(());
        }
        let path = &self.paths[photo];
        let opened = match self.coming.take_if(|(i, _)| *i == photo) {
            Some((_, work)) => work
                .join()
                .map_err(|_| anyhow!("{} could not be read.", path.display()))?,
            None => load_photo(path, self.size.0, self.size.1),
        }?;
        self.ready.push((photo, opened));
        Ok(())
    }
}

/// Every other photo comes closer, the ones between go back.
fn zoom(turn: u32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    ZOOM * if turn.is_multiple_of(2) {
        progress
    } else {
        1.0 - progress
    }
}

/// Blends `over` into the canvas; 1 leaves nothing of what was there.
pub fn mix_in(canvas: &mut Canvas, over: &[u8], part: f32) {
    let part = (part.clamp(0.0, 1.0) * 256.0) as u32;
    let stride = canvas.width * 4;
    for_each_row(canvas, |y, row| {
        let over = &over[y * stride..][..stride];
        for (value, new) in row.iter_mut().zip(over) {
            *value = ((u32::from(*value) * (256 - part) + u32::from(*new) * part) >> 8) as u8;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 160;
    const H: u32 = 90;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("undertone-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_very_thin_picture_does_not_eat_the_memory() {
        let path = file("thin.png");
        RgbaImage::new(1, 30_000).save(&path).unwrap();
        for picture in [load_cover(&path, W, H), load_photo(&path, W, H)] {
            assert_eq!(picture.unwrap().dimensions(), with_margin(W, H));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_tall_photo_is_shown_whole_and_a_wide_one_fills_the_frame() {
        let (tall, wide) = (file("tall.png"), file("wide.png"));
        let red = image::Rgba([200, 0, 0, 255]);
        let blue = image::Rgba([0, 0, 200, 255]);
        let mut photo = RgbaImage::from_pixel(90, 160, red);
        // The top and the bottom, which a crop would lose.
        for x in 0..90 {
            for y in (0..12).chain(148..160) {
                photo.put_pixel(x, y, blue);
            }
        }
        photo.save(&tall).unwrap();
        RgbaImage::from_pixel(320, 200, red).save(&wide).unwrap();
        let shown = load_photo(&tall, W, H).unwrap();
        let (w, h) = shown.dimensions();
        assert!(shown.get_pixel(w / 2, 2)[2] > 150, "the top is there");
        assert!(shown.get_pixel(w / 2, h - 3)[2] > 150, "and the bottom");
        let side = shown.get_pixel(3, h / 2);
        assert!((30..140).contains(&side[0]), "dark at the side: {side:?}");
        let shown = load_photo(&wide, W, H).unwrap();
        assert_eq!(shown.get_pixel(1, 1), &red);
        std::fs::remove_file(tall).unwrap();
        std::fs::remove_file(wide).unwrap();
    }

    #[test]
    fn a_missing_photo_is_named() {
        let error = Album::new(&[file("gone.jpg")], W, H).err().unwrap();
        assert!(error.to_string().contains("gone.jpg"), "{error}");
        assert!(Album::new(&[], W, H).is_err());
    }
}

//! Draws the live picture on its own thread, so the window never stutters.

use crate::ffmpeg::Film;
use crate::model::{Backdrop, FrameSize, Picture, Project, TextMode};
use crate::visual::Shades;
use crate::visual::renderer::Renderer;
use crate::visual::schedule::FPS;
use eframe::egui::ColorImage;
use std::sync::mpsc::{Receiver, Sender, channel};

const LONG_SIDE: u32 = 640;

/// Everything that decides what the picture looks like, apart from time.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    picture: Picture,
    shades: Shades,
    lines: Vec<String>,
    size: (u32, u32),
}

impl Look {
    pub fn of(project: &Project) -> Self {
        let words = &project.words;
        let lines = if words.enabled {
            words.lines()
        } else {
            Vec::new()
        };
        Self {
            picture: project.picture.clone(),
            shades: project.shades(),
            lines: lines.into_iter().map(str::to_owned).collect(),
            size: preview_size(project.frame_size),
        }
    }

    /// While stopped, show a moment where a line is on screen.
    pub fn resting_frame(&self) -> u32 {
        match self.picture.text_mode {
            TextMode::Faint => (self.picture.every_seconds * FPS as f32 / 2.0) as u32,
            TextMode::Off | TextMode::Flash => 0,
        }
    }
}

fn preview_size(size: FrameSize) -> (u32, u32) {
    let (w, h) = size.pixels();
    let long = w.max(h);
    (w * LONG_SIDE / long, h * LONG_SIDE / long)
}

pub struct Drawn {
    pub look: Look,
    pub frame: u32,
    pub result: Result<ColorImage, String>,
}

struct Studio {
    look: Look,
    renderer: Renderer,
    film: Option<Film>,
    pixels: Vec<u8>,
}

impl Studio {
    fn new(look: &Look) -> anyhow::Result<Self> {
        let (w, h) = look.size;
        let lines: Vec<&str> = look.lines.iter().map(String::as_str).collect();
        let film = match &look.picture.backdrop {
            Backdrop::Video(path) => Some(Film::open(path, w, h)?),
            _ => None,
        };
        Ok(Self {
            look: look.clone(),
            renderer: Renderer::new(&look.picture, look.shades, &lines, w, h)?,
            film,
            pixels: vec![0; (w * h * 4) as usize],
        })
    }

    fn draw(&mut self, frame: u32) -> anyhow::Result<ColorImage> {
        let film = match &mut self.film {
            Some(film) => Some(film.next_frame()?),
            None => None,
        };
        self.renderer.render(frame, film, &mut self.pixels);
        let size = [self.look.size.0 as usize, self.look.size.1 as usize];
        Ok(ColorImage::from_rgba_unmultiplied(size, &self.pixels))
    }
}

pub struct Preview {
    ask: Sender<(Look, u32)>,
    done: Receiver<Drawn>,
    pub waiting: bool,
}

impl Preview {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<(Look, u32)>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            let mut studio: Option<Studio> = None;
            while let Ok((look, frame)) = asked.recv() {
                let result = draw(&mut studio, &look, frame).map_err(|e| format!("{e:#}"));
                if tell
                    .send(Drawn {
                        look,
                        frame,
                        result,
                    })
                    .is_err()
                {
                    return;
                }
                wake();
            }
        });
        Self {
            ask,
            done,
            waiting: false,
        }
    }

    /// One request at a time: a slow picture skips frames, never queues them.
    pub fn request(&mut self, look: Look, frame: u32) {
        if !self.waiting {
            self.waiting = self.ask.send((look, frame)).is_ok();
        }
    }

    pub fn take(&mut self) -> Option<Drawn> {
        let drawn = self.done.try_recv().ok()?;
        self.waiting = false;
        Some(drawn)
    }
}

fn draw(studio: &mut Option<Studio>, look: &Look, frame: u32) -> anyhow::Result<ColorImage> {
    let ready = studio.take().filter(|s| s.look == *look);
    let mut current = match ready {
        Some(current) => current,
        None => Studio::new(look)?,
    };
    let image = current.draw(frame)?;
    *studio = Some(current);
    Ok(image)
}

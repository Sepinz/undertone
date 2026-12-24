//! Draws the live picture on its own thread, so the window never stutters.

use crate::ffmpeg::Film;
use crate::model::{Backdrop, FrameSize, Picture, Project, TextMode};
use crate::visual::Shades;
use crate::visual::show::{self, Show};
use eframe::egui::ColorImage;
use std::sync::mpsc::{Receiver, Sender, channel};

const LONG_SIDE: u32 = 640;
/// Ask for this frame to see what is shown while nothing plays.
pub const RESTING: u32 = u32::MAX;

/// Everything that decides what the picture looks like, apart from time.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    picture: Picture,
    shades: Shades,
    lines: Vec<String>,
    size: (u32, u32),
    /// The length of the video, where that changes the picture.
    total: u32,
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
            total: if show::is_framed(&project.picture) {
                project.picture_frames()
            } else {
                0
            },
        }
    }

    /// The same picture for lying faintly over the whole screen. That is faint
    /// enough by itself, so the words are drawn at full strength.
    pub fn over_screen(&self, size: (u32, u32)) -> Self {
        let picture = Picture {
            text_opacity: 1.0,
            framed: false,
            ..self.picture.clone()
        };
        Self {
            picture,
            size,
            total: 0,
            ..self.clone()
        }
    }

    /// Something in it is too quick for a relaxed number of pictures a second.
    pub fn is_quick(&self) -> bool {
        let flashes = self.picture.text_mode == TextMode::Flash && !self.lines.is_empty();
        let film = matches!(self.picture.backdrop, Backdrop::Video(_));
        flashes || film || self.picture.color_hz.is_some()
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

pub struct Studio {
    look: Look,
    show: Show,
    film: Option<Film>,
    pixels: Vec<u8>,
}

impl Studio {
    /// `old` may already have opened the same photos.
    pub fn new(look: &Look, old: Option<Self>) -> anyhow::Result<Self> {
        let (w, h) = look.size;
        let lines: Vec<&str> = look.lines.iter().map(String::as_str).collect();
        let film = match &look.picture.backdrop {
            Backdrop::Video(path) => Some(Film::open(path, w, h)?),
            _ => None,
        };
        let mut show = Show::new(&look.picture, look.shades, &lines, look.size, look.total)?;
        if let Some(old) = old {
            show.reuse(old.show);
        }
        Ok(Self {
            look: look.clone(),
            show,
            film,
            pixels: vec![0; (w * h * 4) as usize],
        })
    }

    pub fn is_for(&self, look: &Look) -> bool {
        self.look == *look
    }

    /// Red, green, blue and a byte to ignore for every pixel.
    pub fn draw(&mut self, frame: u32) -> anyhow::Result<&[u8]> {
        let frame = if frame == RESTING {
            self.show.resting_frame()
        } else {
            frame
        };
        let film = match &mut self.film {
            Some(film) => Some(film.next_frame()?),
            None => None,
        };
        self.show.render(frame, film, &mut self.pixels)?;
        Ok(&self.pixels)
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
    let mut current = match studio.take() {
        Some(current) if current.is_for(look) => current,
        old => Studio::new(look, old)?,
    };
    let size = [look.size.0 as usize, look.size.1 as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, current.draw(frame)?);
    *studio = Some(current);
    Ok(image)
}

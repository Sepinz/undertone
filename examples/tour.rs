//! Uses the real window by script and saves pictures of it, away from the
//! visible screen: `tour folder 1180x780 "click 100 76" "shot words" ...`

use eframe::egui::{
    Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, ScreenshotCallback, Ui,
    ViewportBuilder, ViewportCommand, pos2,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use undertone::{model::templates, store, ui::App};

struct Tour {
    app: App,
    folder: PathBuf,
    steps: VecDeque<Vec<String>>,
    events: VecDeque<Event>,
    not_before: Instant,
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn right(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

impl Tour {
    fn begin(&mut self, ctx: &Context, step: &[String]) {
        let number = |i: usize| step.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0f32);
        let (from, to) = (pos2(number(1), number(2)), pos2(number(3), number(4)));
        match step[0].as_str() {
            "click" => self.events.extend([
                Event::PointerMoved(from),
                press(from, true),
                press(from, false),
            ]),
            "menu" => self.events.extend([
                Event::PointerMoved(from),
                right(from, true),
                right(from, false),
            ]),
            "move" => self.events.push_back(Event::PointerMoved(from)),
            "drag" => {
                self.events
                    .extend([Event::PointerMoved(from), press(from, true)]);
                let path = (1..=6).map(|i| Event::PointerMoved(from.lerp(to, i as f32 / 6.0)));
                self.events.extend(path);
                self.events.push_back(press(to, false));
            }
            "type" => self.events.push_back(Event::Text(step[1..].join(" "))),
            "key" => {
                let modifiers = if step.len() > 2 {
                    Modifiers::COMMAND
                } else {
                    Modifiers::NONE
                };
                let pressed = Key::from_name(&step[1]).expect("a key name");
                self.events.extend([
                    key(pressed, true, modifiers),
                    key(pressed, false, modifiers),
                ]);
            }
            "wait" => {
                self.not_before = Instant::now() + Duration::from_millis(number(1) as u64);
            }
            "close" => ctx.send_viewport_cmd(ViewportCommand::Close),
            "shot" => {
                let path = self.folder.join(format!("{}.png", step[1]));
                let save = ScreenshotCallback::new(move |picture| {
                    let [w, h] = picture.resolution();
                    let rgba = image::ColorType::Rgba8;
                    image::save_buffer(path, picture.as_raw(), w as u32, h as u32, rgba)
                        .expect("picture saved");
                });
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(save));
                self.not_before = Instant::now() + Duration::from_millis(250);
            }
            other => panic!("unknown step {other}"),
        }
    }
}

impl eframe::App for Tour {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        // The person's real mouse and keyboard must not join in.
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_)
                    | Event::PointerGone
                    | Event::PointerButton { .. }
                    | Event::MouseMoved(_)
                    | Event::MouseWheel { .. }
                    | Event::Key { .. }
                    | Event::Text(_)
                    | Event::ModifiersChanged(_)
            )
        });
        raw.focused = true;
        if let Some(event) = self.events.pop_front() {
            if let Event::Key { modifiers, .. } = &event {
                raw.events.push(Event::ModifiersChanged(*modifiers));
            }
            raw.events.push(event);
        } else if Instant::now() >= self.not_before {
            match self.steps.pop_front() {
                Some(step) => self.begin(ctx, &step),
                None => std::process::exit(0),
            }
        }
    }

    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        // Sleep through waits, so the app's own idle behaviour can be measured.
        let wait = self.not_before.saturating_duration_since(Instant::now());
        ui.ctx().request_repaint_after(wait);
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("a folder"));
    let size = args.next().expect("a size");
    let (w, h) = size.split_once('x').expect("a size like 1180x780");
    let size = [w.parse().expect("width"), h.parse().expect("height")];
    let steps = args
        .map(|step| step.split_whitespace().map(str::to_owned).collect())
        .collect();
    let project = std::env::var_os("TOUR_PROJECT")
        .map(|path| store::open(path.as_ref()).expect("project opens").0)
        .unwrap_or_else(|| templates().remove(1).2);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(size)
            .with_position([-6000.0, 0.0])
            .with_active(false),
        system_font_fallback: true,
        ..Default::default()
    };
    eframe::run_native(
        "Undertone tour",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx, project, None);
            app.remember_presets_in(folder.join("tour-presets.json"));
            Ok(Box::new(Tour {
                app,
                folder,
                steps,
                events: VecDeque::new(),
                not_before: Instant::now() + Duration::from_millis(2500),
            }))
        }),
    )
}

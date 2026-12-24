//! Uses the whole window without a screen, a speaker or a microphone.

use super::*;
use crate::model::{AmbienceKind, AmbienceLayer, Backdrop, FrameSize, TextMode, ToneMode};
use eframe::App as _;
use egui::{Event, PointerButton, RawInput, Rect, pos2};

struct Window {
    ctx: egui::Context,
    app: App,
    frame: eframe::Frame,
    session: PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.session);
    }
}

impl Window {
    fn open(name: &str, project: Project) -> Self {
        let session = std::env::temp_dir().join(format!(
            "undertone-ui-{}-{name}.undertone",
            std::process::id()
        ));
        let ctx = egui::Context::default();
        let app = App::new(&ctx, project, Some(session.clone()));
        let mut window = Self {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            session,
        };
        window.step(vec![]);
        window.step(vec![]);
        window
    }

    fn step(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 780.0))),
            events,
            focused: true,
            ..Default::default()
        };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut output = self.ctx.run_ui(input, |ui| app.ui(ui, frame));
        output.textures_delta.clear();
    }

    fn drag(&mut self, from: egui::Pos2, to: egui::Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.step(vec![Event::PointerMoved(from)]);
        self.step(vec![button(from, true)]);
        self.step(vec![Event::PointerMoved(to)]);
        self.step(vec![button(to, false)]);
        self.step(vec![]);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.drag(pos2(x, y), pos2(x, y));
    }

    fn settle(&mut self) {
        std::thread::sleep(SETTLE);
        self.step(vec![]);
    }
}

#[test]
fn changes_are_kept_and_can_be_undone() {
    let start = templates().remove(1).2;
    let mut window = Window::open("undo", start.clone());
    window.click(1110.0, 638.0);
    assert!(window.app.project.words.silent, "clicking Silent works");
    window.settle();
    assert_eq!(
        store::open_session(&window.session).unwrap(),
        window.app.project,
        "the session file follows the changes"
    );
    window.app.project.words.depth_db = 30.0;
    window.step(vec![]);
    let changed = window.app.project.clone();
    window.app.undo();
    assert_eq!(window.app.project.words.depth_db, start.words.depth_db);
    assert!(window.app.project.words.silent);
    window.app.undo();
    assert_eq!(window.app.project, start);
    window.app.undo();
    assert_eq!(
        window.app.project, start,
        "nothing left to undo is harmless"
    );
    window.app.redo();
    window.app.redo();
    assert_eq!(window.app.project, changed);
}

#[test]
fn dragging_the_line_down_hides_the_words_deeper() {
    let mut window = Window::open("drag", templates().remove(1).2);
    window.drag(pos2(600.0, 664.0), pos2(600.0, 720.0));
    let deep = window.app.project.words.depth_db;
    window.drag(pos2(600.0, 720.0), pos2(600.0, 620.0));
    let shallow = window.app.project.words.depth_db;
    assert!(deep > 25.0 && shallow < 10.0, "{deep} then {shallow}");
}

#[test]
fn every_screen_draws_in_every_state() {
    let mut window = Window::open("states", Project::default());
    for tab in [Tab::Sound, Tab::Words, Tab::Picture] {
        window.app.tab = tab;
        for (mode, text, size) in [
            (ToneMode::Steady, TextMode::Off, FrameSize::Tall),
            (ToneMode::Binaural, TextMode::Faint, FrameSize::Square),
            (ToneMode::Pulse, TextMode::Flash, FrameSize::Wide720),
        ] {
            window.app.project = templates().remove(0).2;
            for tone in &mut window.app.project.tones {
                tone.mode = mode;
            }
            window.app.project.picture.text_mode = text;
            window.app.project.frame_size = size;
            window.app.project.picture.backdrop = Backdrop::Image("missing.png".into());
            window.app.own_voice = mode == ToneMode::Pulse;
            window.app.show_export = mode == ToneMode::Binaural;
            window.step(vec![]);
        }
        window.app.project = Project {
            tones: vec![],
            ambience: vec![],
            ..Default::default()
        };
        window.app.project.words.enabled = false;
        window.app.show_export = false;
        window.step(vec![]);
    }
}

#[test]
fn a_broken_project_file_changes_nothing() {
    let mut window = Window::open("broken", templates().remove(2).2);
    let before = window.app.project.clone();
    window.app.open_project(Path::new("no such file.undertone"));
    window.step(vec![]);
    assert_eq!(window.app.project, before);
    assert!(window.app.notice.as_ref().is_some_and(|n| n.is_problem));
}

#[test]
fn undo_after_opening_goes_back_to_the_right_file() {
    let [one, two] = [2, 3].map(|i| templates().remove(i).2);
    let mut window = Window::open("files", one.clone());
    let file = window
        .session
        .with_file_name("undertone-ui-second.undertone");
    store::save(&file, &two).unwrap();
    window.app.file = Some("first.undertone".into());
    window.app.open_project(&file);
    window.step(vec![]);
    assert_eq!(window.app.project, two);
    assert_eq!(window.app.file.as_deref(), Some(file.as_path()));
    window.app.undo();
    assert_eq!(window.app.project, one);
    assert_eq!(
        window.app.file.as_deref(),
        Some(Path::new("first.undertone"))
    );
    window.app.redo();
    assert_eq!(window.app.project, two);
    assert_eq!(window.app.file.as_deref(), Some(file.as_path()));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn a_missing_sound_is_tried_again() {
    let mut window = Window::open("retry", Project::default());
    let missing = AmbienceKind::File("C:\\no such file.mp3".into());
    window.app.project.ambience = vec![AmbienceLayer {
        kind: missing,
        volume: 0.5,
    }];
    let waited = Instant::now();
    while !window.app.incomplete {
        assert!(waited.elapsed() < Duration::from_secs(20), "never prepared");
        std::thread::sleep(Duration::from_millis(50));
        window.step(vec![]);
    }
    assert!(!window.app.preparing, "a problem does not block for ever");
    window.app.open_export();
    window.step(vec![]);
    assert!(window.app.preparing, "opening Export tries again");
}

#[test]
fn the_sleep_timer_waits_until_something_plays() {
    let mut window = Window::open("sleep", Project::default());
    let half_hour = Some(Duration::from_secs(1800));
    window.app.player.set_sleep(half_hour);
    window.step(vec![]);
    assert_eq!(window.app.player.sleep_length(), half_hour);
    assert_eq!(window.app.player.sleep_left(), None);
    assert!(
        !window.app.closing_loses_work(),
        "it is not part of the project"
    );
    assert!(window.app.notice.is_none());
}

/// Asks the window to close the way Windows does, and says if it refused.
fn refuses_to_close(window: &mut Window, minimized: bool) -> bool {
    let mut input = RawInput::default();
    let info = input.viewports.entry(input.viewport_id).or_default();
    info.minimized = Some(minimized);
    info.events.push(egui::ViewportEvent::Close);
    let (app, frame) = (&mut window.app, &mut window.frame);
    let output = window.ctx.run_logic(&input, |ctx| app.logic(ctx, frame));
    output
        .viewport_commands
        .values()
        .flatten()
        .any(|command| *command == egui::ViewportCommand::CancelClose)
}

#[test]
fn closing_asks_only_when_work_would_be_lost() {
    let mut window = Window::open("closing", templates().remove(1).2);
    window.app.project.words.depth_db = 30.0;
    window.step(vec![]);
    assert!(!refuses_to_close(&mut window, false), "it keeps its work");
    window.app.session = None;
    for minimized in [false, true] {
        window.app.leaving = None;
        assert!(refuses_to_close(&mut window, minimized));
        assert!(matches!(window.app.leaving, Some(Leaving::Close)));
    }
    window.step(vec![]);
    window.app.file = Some(window.session.clone());
    window.app.save_project(rfd::FileDialog::new());
    assert!(!refuses_to_close(&mut window, false), "saved work is safe");
}

#[test]
fn going_to_another_project_asks_about_unsaved_work_first() {
    let mut window = Window::open("leaving", templates().remove(1).2);
    let ctx = window.ctx.clone();
    window.app.leave_for(Leaving::New(2), &ctx);
    assert_eq!(
        window.app.project,
        templates().remove(2).2,
        "nothing to lose"
    );

    window.app.project.words.depth_db = 30.0;
    let edited = window.app.project.clone();
    window.app.leave_for(Leaving::New(3), &ctx);
    window.step(vec![]);
    assert_eq!(window.app.project, edited, "waits for the answer");
    window.app.leave_if_saved(&ctx);
    assert_eq!(window.app.project, edited, "not saved, so it stays");

    window.app.leave_for(Leaving::New(3), &ctx);
    window.app.file = Some(window.session.clone());
    window.app.save_project(rfd::FileDialog::new());
    window.app.leave_if_saved(&ctx);
    assert_eq!(window.app.project, templates().remove(3).2);
    window.app.undo();
    window.app.session = None;
    assert_eq!(window.app.project, edited);
    assert!(!window.app.closing_loses_work(), "undo knows it was saved");
}

#[test]
fn undo_never_leaves_the_file_a_window_was_opened_for() {
    let mut window = Window::open("started", templates().remove(1).2);
    let (file, project) = (window.session.clone(), templates().remove(3).2);
    store::save(&file, &project).unwrap();
    window.app.session = None;
    window.app.start_with(&file);
    window.app.undo();
    assert_eq!(window.app.project, project);
    assert!(!window.app.closing_loses_work());
}

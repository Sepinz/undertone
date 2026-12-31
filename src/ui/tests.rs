//! Uses the whole window without a screen, a speaker or a microphone.

use super::*;
use crate::journey::Starter;
use crate::model::{AmbienceKind, AmbienceLayer, Backdrop, FrameSize, TextMode, ToneMode};
use eframe::App as _;
use egui::{Event, PointerButton, RawInput, Rect, pos2};

struct Window {
    ctx: egui::Context,
    app: App,
    frame: eframe::Frame,
    session: PathBuf,
    /// What the last step asked of the real window.
    commands: Vec<egui::ViewportCommand>,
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
            commands: vec![],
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
        let root = output.viewport_output.remove(&egui::ViewportId::ROOT);
        self.commands = root.map(|root| root.commands).unwrap_or_default();
    }

    fn right_click(&mut self, x: f32, y: f32) {
        let button = |pressed| Event::PointerButton {
            pos: pos2(x, y),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.step(vec![Event::PointerMoved(pos2(x, y))]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        self.step(vec![]);
    }

    /// Clicks, and returns what the release asked of the real window.
    fn choose(&mut self, x: f32, y: f32) -> Vec<egui::ViewportCommand> {
        let button = |pressed| Event::PointerButton {
            pos: pos2(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.step(vec![Event::PointerMoved(pos2(x, y))]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        std::mem::take(&mut self.commands)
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
            (ToneMode::Layered, TextMode::Off, FrameSize::Tall),
            (ToneMode::Circling, TextMode::Faint, FrameSize::Square),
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
            if mode != ToneMode::Steady {
                window.app.project.begin_journey(Starter::RainToOcean);
            }
            window.app.at_journey_end = mode == ToneMode::Pulse;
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

#[test]
fn a_journey_end_is_changed_without_touching_the_start() {
    let mut window = Window::open("journey", templates().remove(1).2);
    let start = window.app.project.clone();
    window.app.project.begin_journey(Starter::Own);
    window.app.at_journey_end = true;
    window.step(vec![]);
    let mut tone = window.app.shown_tone(0);
    tone.hz = 200.0;
    window.app.change_tone(0, tone);
    window.app.shown_ambience().clear();
    window.step(vec![]);
    let project = &window.app.project;
    assert_eq!(project.tones, start.tones);
    assert_eq!(project.ambience, start.ambience);
    let end = project.sound_at(1.0);
    assert_eq!(end.tones[0].hz, 200.0);
    assert_eq!(end.ambience[0].volume, 0.0);

    window.app.add_tone();
    window.step(vec![]);
    let journey = window.app.project.journey.as_ref().unwrap();
    assert_eq!(journey.tones.len(), window.app.project.tones.len());

    window.app.undo();
    window.app.undo();
    window.step(vec![]);
    assert!(window.app.project.journey.is_none());
    assert_eq!(window.app.project, start);
    assert_eq!(*window.app.shown_ambience(), start.ambience);
}

#[test]
fn words_can_sink_along_the_journey() {
    let mut window = Window::open("sink", Project::default());
    window.app.project.begin_journey(Starter::WordsSink);
    window.step(vec![]);
    let [start, end] = [0.0, 1.0].map(|t| window.app.project.sound_at(t).depth_db);
    assert!(start < 6.0 && end > 15.0, "{start} {end}");
    window.app.at_journey_end = true;
    window.click(500.0, 740.0);
    let project = &window.app.project;
    assert_eq!(project.sound_at(0.0).depth_db, start, "only the end moved");
    assert!(project.sound_at(1.0).depth_db > end);
}

#[test]
fn a_natural_voice_that_is_missing_falls_back() {
    let mut window = Window::open("natural", Project::default());
    window.app.project.words.voice_id = "kokoro:nobody".into();
    window.app.tab = Tab::Words;
    window.app.show_voices = true;
    window.step(vec![]);
    for _ in 0..600 {
        if !window.app.preparing {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        window.step(vec![]);
    }
    assert_eq!(
        window.app.assets.voice.len(),
        Project::default().words.lines().len()
    );
    window.app.show_voices = false;
    window.step(vec![]);
}

#[test]
fn the_night_look_is_remembered_and_follows_the_sleep_timer() {
    let mut window = Window::open("night", Project::default());
    let file = window.session.with_extension("settings");
    let ctx = window.ctx.clone();
    window.app.remember_settings_in(file.clone(), &ctx);
    let day = colors().mist;
    window.click(1035.0, 30.0);
    assert!(window.app.settings.night, "the moon button works");
    assert!(Settings::load(&file).night);
    assert_ne!(colors().mist, day);
    assert_eq!(ctx.global_style().visuals.panel_fill, colors().mist);
    window.click(1035.0, 30.0);
    assert_eq!(colors().mist, day);

    window.app.dim_for_sleep(&ctx);
    assert!(!window.app.settings.night, "no timer, no change");
    window.app.player.set_sleep(Some(Duration::from_secs(900)));
    window.app.dim_for_sleep(&ctx);
    assert!(window.app.settings.night);
    window.app.settings = Settings {
        night: false,
        night_with_sleep: false,
        ..Settings::default()
    };
    window.app.dim_for_sleep(&ctx);
    assert!(!window.app.settings.night, "the choice is respected");
    std::fs::remove_file(file).unwrap();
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
    window
        .app
        .leave_for(Leaving::New(Box::new(templates().remove(2).2)), &ctx);
    assert_eq!(
        window.app.project,
        templates().remove(2).2,
        "nothing to lose"
    );

    window.app.project.words.depth_db = 30.0;
    let edited = window.app.project.clone();
    window
        .app
        .leave_for(Leaving::New(Box::new(templates().remove(3).2)), &ctx);
    window.step(vec![]);
    assert_eq!(window.app.project, edited, "waits for the answer");
    window.app.leave_if_saved(&ctx);
    assert_eq!(window.app.project, edited, "not saved, so it stays");

    window
        .app
        .leave_for(Leaving::New(Box::new(templates().remove(3).2)), &ctx);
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

#[test]
fn a_movie_of_photos_is_kept_when_another_backdrop_is_tried() {
    let photo = std::env::temp_dir().join(format!("undertone-ui-{}.png", std::process::id()));
    image::RgbaImage::new(60, 40).save(&photo).unwrap();
    let mut window = Window::open("movie", Project::default());
    window.app.tab = Tab::Picture;
    window.app.add_photos(vec![photo.clone(); 5]);
    for framed in [false, true] {
        window.app.project.picture.framed = framed;
        window.step(vec![]);
        assert_eq!(window.app.project.picture.backdrop, Backdrop::Photos);
    }
    assert!(window.app.action.is_none(), "photos are there already");
    window.app.project.picture.backdrop = Backdrop::Stars;
    window.step(vec![]);
    window.settle();
    let kept = store::open_session(&window.session).unwrap();
    assert_eq!(kept.picture.photos.len(), 5);
    std::fs::remove_file(photo).unwrap();
}

#[test]
fn own_themes_and_presets_can_be_kept_used_and_removed() {
    use crate::presets::Kind;
    let mut window = Window::open("presets", templates().remove(1).2);
    assert!(!window.app.keep_preset(Kind::Start, "Mine"), "no place yet");
    let file = window.session.with_extension("json");
    window.app.remember_presets_in(file.clone());
    window.app.project.words.text = "I made this".into();
    window.app.project.minutes = 7.0;
    assert!(window.app.keep_preset(Kind::Start, "Mine"));

    // The window for the name takes typing at once, and Enter saves.
    window.app.asking = Some(Asking::Name(Kind::Theme, String::new()));
    window.step(vec![]);
    window.step(vec![]);
    window.step(vec![Event::Text("My words".into())]);
    let enter = |pressed| Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    window.step(vec![enter(true), enter(false)]);
    window.step(vec![]);
    assert!(window.app.asking.is_none(), "answered");
    assert_eq!(window.app.presets.themes[0].name, "My words");

    window.app.project = templates().remove(0).2;
    window.app.saved = Some(window.app.project.clone());
    window.app.action = Some(Action::NewFromOwn(0));
    window.step(vec![]);
    let project = &window.app.project;
    assert_eq!((project.name.as_str(), project.minutes), ("Mine", 7.0));
    assert_eq!(project.words.text, "I made this");

    // Another start of the app finds them again.
    let mut later = Window::open("presets-later", Project::default());
    later.app.remember_presets_in(file.clone());
    assert_eq!(later.app.presets, window.app.presets);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn a_recipe_from_the_guide_is_one_click_away() {
    const NEW_FROM: (f32, f32) = (415.0, 31.0);
    let mut window = Window::open("recipe", templates().remove(1).2);
    window.click(NEW_FROM.0, NEW_FROM.1);
    window.click(415.0, 256.0);
    window.step(vec![]);
    assert_eq!(window.app.project.name, "Healing and rest");
    assert_eq!(window.app.project.tones[0].hz, 285.0);

    window.click(NEW_FROM.0, NEW_FROM.1);
    window.click(415.0, 484.0);
    window.click(640.0, 484.0);
    window.step(vec![]);
    assert_eq!(window.app.project.name, "Root chakra");

    // Work that was never saved is asked about first.
    window.app.project.words.text = "My own words".into();
    window.step(vec![]);
    window.app.action = Some(Action::New("Third eye"));
    window.step(vec![]);
    assert!(window.app.leaving.is_some());
    assert_eq!(window.app.project.words.text, "My own words");
}

#[test]
fn a_question_about_a_preset_does_not_follow_to_another_project() {
    let mut window = Window::open("asking", templates().remove(1).2);
    window.app.asking = Some(Asking::Name(crate::presets::Kind::Start, "Old".into()));
    window.app.start_from(templates().remove(0).2);
    assert!(window.app.asking.is_none());
}

/// Where the entries of the menu are, from the place of the right-click.
const COPY: f32 = 63.0;
const PASTE: f32 = 101.0;

#[test]
fn copied_text_can_be_pasted_with_the_right_click_menu() {
    use egui::ViewportCommand::RequestPaste;
    let mut window = Window::open("paste", templates().remove(1).2);
    window.app.tab = Tab::Words;
    window.app.project.words.text = String::new();
    window.step(vec![]);
    // Without a click in the field first: the menu itself must be enough.
    window.right_click(90.0, 170.0);
    let asked = window.choose(117.0, 170.0 + PASTE);
    assert!(asked.contains(&RequestPaste), "{asked:?}");
    window.step(vec![Event::Paste("I am calm\nI sleep".into())]);
    assert_eq!(window.app.project.words.text, "I am calm\nI sleep");
}

#[test]
fn a_right_click_keeps_what_was_selected() {
    use egui::ViewportCommand::RequestCopy;
    let mut window = Window::open("copy", templates().remove(1).2);
    window.app.tab = Tab::Words;
    window.app.project.words.text = "I breathe slowly".into();
    window.step(vec![]);
    window.drag(pos2(20.0, 165.0), pos2(300.0, 165.0));
    window.right_click(90.0, 170.0);
    let asked = window.choose(117.0, 170.0 + COPY);
    assert!(asked.contains(&RequestCopy), "{asked:?}");
    // What was selected is still selected, so pasting replaces all of it.
    window.step(vec![Event::Paste("New".into())]);
    assert_eq!(window.app.project.words.text, "New");
}

#[test]
fn copy_is_off_while_nothing_is_selected() {
    let mut window = Window::open("copy-nothing", templates().remove(1).2);
    window.app.tab = Tab::Words;
    window.step(vec![]);
    window.right_click(90.0, 170.0);
    let asked = window.choose(117.0, 170.0 + COPY);
    assert!(!asked.contains(&egui::ViewportCommand::RequestCopy));
}

#[test]
fn the_name_of_the_project_takes_pasted_text() {
    let mut window = Window::open("paste-name", templates().remove(1).2);
    window.app.project.name = String::new();
    window.right_click(200.0, 30.0);
    window.choose(227.0, 30.0 + PASTE);
    window.step(vec![Event::Paste("Evening\r\n".into())]);
    assert_eq!(window.app.project.name.trim(), "Evening");
}

#[test]
fn pasting_with_the_menu_puts_the_text_where_the_click_was() {
    let mut window = Window::open("paste-place", templates().remove(1).2);
    window.app.tab = Tab::Words;
    window.app.project.words.text = "one\ntwo".into();
    window.step(vec![]);
    // The end of the first line.
    window.right_click(300.0, 165.0);
    window.choose(327.0, 165.0 + PASTE);
    window.step(vec![Event::Paste("!".into())]);
    assert_eq!(window.app.project.words.text, "one!\ntwo");
}

/// The Words tab with this text, its first line selected and the menu open.
fn menu_on_first_line(name: &str, text: &str) -> Window {
    let mut window = Window::open(name, templates().remove(1).2);
    window.app.tab = Tab::Words;
    window.app.project.words.text = text.into();
    window.step(vec![]);
    window.drag(pos2(20.0, 165.0), pos2(300.0, 165.0));
    window.right_click(35.0, 165.0);
    window
}

#[test]
fn typing_with_the_menu_open_replaces_the_selection_only_once() {
    let mut window = menu_on_first_line("menu-typing", "first line\nsecond line");
    for letter in ["N", "e", "w"] {
        window.step(vec![Event::Text(letter.into())]);
    }
    assert_eq!(window.app.project.words.text, "New\nsecond line");
}

#[test]
fn a_click_in_the_text_closes_the_menu_and_moves_the_cursor() {
    let mut window = menu_on_first_line("menu-leave", "first line\nsecond line");
    window.click(350.0, 184.0);
    window.step(vec![Event::Text("!".into())]);
    assert_eq!(window.app.project.words.text, "first line\nsecond line!");
}

#[test]
fn a_right_click_beside_the_selection_moves_the_cursor() {
    let mut window = menu_on_first_line("menu-beside", "one\ntwo");
    window.click(350.0, 300.0);
    window.drag(pos2(20.0, 165.0), pos2(300.0, 165.0));
    window.right_click(300.0, 184.0);
    window.choose(327.0, 184.0 + PASTE);
    window.step(vec![Event::Paste("!".into())]);
    assert_eq!(window.app.project.words.text, "one\ntwo!");
}

#[test]
fn a_name_for_a_preset_can_be_pasted() {
    use crate::presets::Kind;
    let mut window = Window::open("paste-preset", templates().remove(1).2);
    window.app.asking = Some(Asking::Name(Kind::Theme, String::new()));
    // It takes a few frames to find its place in the middle.
    for _ in 0..4 {
        window.step(vec![]);
    }
    let field = window.ctx.memory(|m| m.focused()).expect("the name field");
    let place = window
        .ctx
        .read_response(field)
        .expect("drawn")
        .rect
        .center();
    window.right_click(place.x, place.y);
    let asked = window.choose(place.x + 27.0, place.y + PASTE);
    assert!(
        asked.contains(&egui::ViewportCommand::RequestPaste),
        "{asked:?}"
    );
    window.step(vec![Event::Paste("Morning".into())]);
    assert!(matches!(&window.app.asking, Some(Asking::Name(_, name)) if name == "Morning"));
}

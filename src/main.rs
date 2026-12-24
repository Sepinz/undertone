// No console window behind the app in finished builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{IconData, ViewportBuilder};
use std::path::PathBuf;
use undertone::model::templates;
use undertone::store;
use undertone::ui::App;

fn main() -> eframe::Result {
    #[cfg(windows)]
    tell_installer_we_run();
    // Opening a project file with the app passes its path.
    let given = std::env::args_os().nth(1).map(PathBuf::from);
    // A window for one file, or a second window, must not write over the work
    // that the main window keeps. Those windows ask before closing instead.
    let claim = match &given {
        Some(_) => None,
        None => store::claim_session(),
    };
    let session = claim.as_ref().map(|claim| claim.path.clone());
    let project = session
        .as_deref()
        .and_then(store::open_session)
        .or_else(|| {
            let calm = templates().into_iter().nth(1);
            calm.map(|(_, _, project)| project)
        })
        .unwrap_or_default();
    let keeps_work = session.is_some();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Undertone")
            .with_app_id("undertone")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([980.0, 620.0])
            .with_icon(icon()),
        centered: true,
        // Letters the main font lacks come from the fonts Windows has.
        system_font_fallback: true,
        ..Default::default()
    };
    eframe::run_native(
        "Undertone",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx, project, session);
            if let Some(file) = store::settings_path() {
                app.remember_settings_in(file, &cc.egui_ctx);
            }
            if let Some(file) = store::presets_path() {
                app.remember_presets_in(file);
            }
            match given {
                Some(path) => app.start_with(&path),
                None if !keeps_work => app.explain_second_window(),
                None => {}
            }
            Ok(Box::new(app))
        }),
    )
}

/// The installer looks for this name, so that it asks to close the app first
/// instead of replacing or removing a program that is running.
#[cfg(windows)]
fn tell_installer_we_run() {
    use windows::{Win32::System::Threading::CreateMutexW, core::w};
    // SAFETY: the name is a constant that ends in a zero, and no other pointers
    // are passed. Windows closes the handle when the app ends, as intended.
    // Without the mutex, only the installer's reminder is missing.
    let _ = unsafe { CreateMutexW(None, false, w!("UndertoneIsOpen")) };
}

fn icon() -> IconData {
    const SIZE: u32 = 64;
    IconData {
        rgba: undertone::icon::draw(SIZE),
        width: SIZE,
        height: SIZE,
    }
}

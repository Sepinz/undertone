//! A text field with the right-click menu people expect: Cut, Copy, Paste.

use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{Button, PointerButton, Response, TextEdit, Ui, ViewportCommand};

/// Adds the field together with its menu.
pub fn text_box(ui: &mut Ui, field: TextEdit) -> Response {
    let output = field.show(ui);
    let response = output.response.response;
    let mut state = output.state;
    let selected = keep_selection(ui, &response, &mut state);
    let has_text = selected.is_some_and(|range| !range.is_empty());
    response.context_menu(|ui| {
        ui.set_min_width(130.0);
        let entries = [
            ("Cut", "Ctrl+X", has_text, ViewportCommand::RequestCut),
            ("Copy", "Ctrl+C", has_text, ViewportCommand::RequestCopy),
            ("Paste", "Ctrl+V", true, ViewportCommand::RequestPaste),
        ];
        for (name, keys, usable, command) in entries {
            let entry = Button::new(name).shortcut_text(keys);
            if ui.add_enabled(usable, entry).clicked() {
                // The click took the focus and the selection with it.
                state.cursor.set_char_range(selected);
                state.clone().store(ui.ctx(), response.id);
                response.request_focus();
                ui.ctx().send_viewport_cmd(command);
                ui.close();
            }
        }
    });
    response
}

/// egui drops the selection on every press, also of the right button, so the
/// menu would have nothing to copy. This puts it back after a right-click on
/// it, and remembers it while a click in the menu takes the focus away.
fn keep_selection(ui: &Ui, response: &Response, state: &mut TextEditState) -> Option<CCursorRange> {
    let id = response.id.with("kept selection");
    let now = state.cursor.char_range();
    let kept: Option<CCursorRange> = ui.data(|data| data.get_temp(id)).flatten();
    let (pressed, held) = ui.input(|i| {
        let right = PointerButton::Secondary;
        let held = i.pointer.button_down(right) || i.pointer.button_released(right);
        (i.pointer.button_pressed(right), held)
    });
    let selected = if held && response.contains_pointer() {
        // A click beside the selection moves the cursor there instead.
        if pressed && !click_is_inside(kept, now) {
            now
        } else {
            kept
        }
    } else if response.has_focus() {
        now
    } else if response.context_menu_opened() {
        kept
    } else {
        None
    };
    if held && selected != now {
        state.cursor.set_char_range(selected);
        state.clone().store(ui.ctx(), response.id);
    }
    ui.data_mut(|data| data.insert_temp(id, selected));
    selected
}

fn click_is_inside(selection: Option<CCursorRange>, click: Option<CCursorRange>) -> bool {
    selection.zip(click).is_some_and(|(selection, click)| {
        let (a, b) = (selection.primary.index, selection.secondary.index);
        a != b && (a.min(b)..=a.max(b)).contains(&click.primary.index)
    })
}

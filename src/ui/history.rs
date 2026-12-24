//! Undo and redo, which also remember which file each project belongs to.

use super::App;
use crate::model::Project;
use std::path::PathBuf;
use std::time::Instant;

const UNDO_STEPS: usize = 60;

struct Step {
    project: Project,
    /// Set when this step crosses into another project. Without it, Save after
    /// Undo could write over the wrong project.
    origin: Option<Origin>,
}

/// Where a project belongs, and how it was when last saved.
struct Origin {
    file: Option<PathBuf>,
    saved: Option<Project>,
}

#[derive(Default)]
pub(super) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl App {
    pub(super) fn undo(&mut self) {
        self.register_edit();
        self.close_change();
        if let Some(earlier) = self.history.undo.pop() {
            let now = self.travel(earlier);
            self.history.redo.push(now);
        }
    }

    pub(super) fn redo(&mut self) {
        self.register_edit();
        self.close_change();
        if let Some(later) = self.history.redo.pop() {
            let now = self.travel(later);
            self.history.undo.push(now);
        }
    }

    /// Goes to `step` and returns the way back.
    fn travel(&mut self, step: Step) -> Step {
        let origin = step.origin.map(|origin| Origin {
            file: std::mem::replace(&mut self.file, origin.file),
            saved: std::mem::replace(&mut self.saved, origin.saved),
        });
        let project = std::mem::replace(&mut self.project, step.project);
        self.adopt();
        Step { project, origin }
    }

    /// Starts working on another project. Undo brings the old one back.
    pub(super) fn switch_to(&mut self, project: Project, file: Option<PathBuf>) {
        self.register_edit();
        self.close_change();
        let saved = Some(project.clone());
        let step = Step {
            project,
            origin: Some(Origin { file, saved }),
        };
        let back = self.travel(step);
        self.remember(back);
        self.own_voice = false;
        self.at_journey_end = false;
        self.use_new_voice = false;
        self.asking = None;
    }

    /// For a window that starts with a file, so Undo cannot leave that file.
    pub(super) fn forget_history(&mut self) {
        self.history = History::default();
    }

    fn remember(&mut self, step: Step) {
        self.history.undo.push(step);
        let extra = self.history.undo.len().saturating_sub(UNDO_STEPS);
        self.history.undo.drain(..extra);
        self.history.redo.clear();
    }

    /// Use the current project without recording it as a new change.
    fn adopt(&mut self) {
        self.seen = self.project.clone();
        self.before_change = None;
        self.changed_at = Some(Instant::now());
        self.push_to_player();
    }

    /// Notices what the person just changed, and lets them hear it.
    pub(super) fn register_edit(&mut self) {
        if self.project == self.seen {
            return;
        }
        let before = std::mem::replace(&mut self.seen, self.project.clone());
        self.before_change.get_or_insert(before);
        self.changed_at = Some(Instant::now());
        self.push_to_player();
    }

    /// Puts the change being made, if any, on the undo list.
    pub(super) fn close_change(&mut self) {
        if let Some(project) = self.before_change.take()
            && project != self.project
        {
            self.remember(Step {
                project,
                origin: None,
            });
        }
    }
}

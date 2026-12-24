//! The person's own word themes and starting points, next to the ready-made ones.

use crate::model::{Project, Words};
use crate::store;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_NAME_CHARS: usize = 40;
/// More would not fit in a menu.
const MOST: usize = 20;
/// Far more than that many can take. A bigger file is not ours.
const LARGEST: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnTheme {
    pub name: String,
    /// One sentence per line, as on the Words tab.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnStart {
    pub name: String,
    pub project: Project,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presets {
    pub themes: Vec<OwnTheme>,
    pub starts: Vec<OwnStart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Theme,
    Start,
}

/// One line without stray spaces, short enough for a menu.
pub fn tidy(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(MAX_NAME_CHARS).collect();
    name.trim_end().to_owned()
}

fn same(one: &str, two: &str) -> bool {
    one.to_lowercase() == two.to_lowercase()
}

/// `list` with `new` in place of the one it replaces, or else at the end.
fn put<T: Clone>(list: &[T], new: T, replaces: impl Fn(&T) -> bool) -> Result<Vec<T>> {
    let known = list.iter().any(&replaces);
    ensure!(
        known || list.len() < MOST,
        "You already have {MOST} of these. Remove one first."
    );
    let kept = list.iter().map(|old| {
        if replaces(old) {
            new.clone()
        } else {
            old.clone()
        }
    });
    let added = (!known).then(|| new.clone());
    Ok(kept.chain(added).collect())
}

impl Presets {
    /// Fails when there is a file that cannot be used, so that it is never written
    /// over. A damaged one is set aside, and then the next try starts afresh.
    pub fn load(path: &Path) -> Result<Self> {
        const FAILED: &str = "Could not read your own presets";
        let size = match std::fs::metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            found => found.context(FAILED)?.len(),
        };
        let bytes = if size <= LARGEST {
            std::fs::read(path).context(FAILED)?
        } else {
            Vec::new()
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(kept) => Ok(kept.sanitized()),
            Err(_) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
                let aside = path.with_extension(format!("{now}.damaged"));
                std::fs::rename(path, &aside).context(FAILED)?;
                bail!(
                    "The file with your own presets was damaged. It is kept as {}, and new \
                     ones start in a fresh file.",
                    aside.display()
                )
            }
        }
    }

    fn sanitized(&self) -> Self {
        let themes = self.themes.iter().map(|theme| OwnTheme {
            name: tidy(&theme.name),
            text: theme.text.clone(),
        });
        let starts = self.starts.iter().map(|start| OwnStart {
            name: tidy(&start.name),
            project: start.project.sanitized(),
        });
        Self {
            themes: themes.filter(|t| !t.name.is_empty()).take(MOST).collect(),
            starts: starts.filter(|s| !s.name.is_empty()).take(MOST).collect(),
        }
    }

    pub fn has(&self, kind: Kind, name: &str) -> bool {
        let name = tidy(name);
        match kind {
            Kind::Theme => self.themes.iter().any(|t| same(&t.name, &name)),
            Kind::Start => self.starts.iter().any(|s| same(&s.name, &name)),
        }
    }

    /// Keeps the sentences of `words`, instead of a theme with the same name.
    pub fn with_theme(&self, name: &str, words: &Words) -> Result<Self> {
        let theme = OwnTheme {
            name: tidy(name),
            text: words.lines().join("\n"),
        };
        ensure!(!theme.name.is_empty(), "Give it a name first.");
        ensure!(!theme.text.is_empty(), "There are no sentences to keep.");
        let name = theme.name.clone();
        Ok(Self {
            themes: put(&self.themes, theme, |old| same(&old.name, &name))?,
            ..self.clone()
        })
    }

    /// Keeps everything in `project`, instead of a preset with the same name.
    pub fn with_start(&self, name: &str, project: &Project) -> Result<Self> {
        let name = tidy(name);
        ensure!(!name.is_empty(), "Give it a name first.");
        let start = OwnStart {
            name: name.clone(),
            project: Project {
                name: name.clone(),
                ..project.clone()
            },
        };
        Ok(Self {
            starts: put(&self.starts, start, |old| same(&old.name, &name))?,
            ..self.clone()
        })
    }

    pub fn without(&self, kind: Kind, name: &str) -> Self {
        let mut left = self.clone();
        match kind {
            Kind::Theme => left.themes.retain(|t| !same(&t.name, name)),
            Kind::Start => left.starts.retain(|s| !same(&s.name, name)),
        }
        left
    }
}

/// Changes what is kept in the file. Another window may have changed it too, so
/// it is read again first.
pub fn change(path: &Path, edit: impl FnOnce(&Presets) -> Result<Presets>) -> Result<Presets> {
    let new = edit(&Presets::load(path)?)?;
    let text = serde_json::to_string_pretty(&new)?;
    ensure!(text.len() as u64 <= LARGEST, "That is too much to keep.");
    store::replace(path, &text).context("Could not keep your presets")?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::templates;
    use std::path::PathBuf;

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "undertone-presets-{}-{name}.json",
            std::process::id()
        ))
    }

    fn words(text: &str) -> Words {
        Words {
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn themes_and_starts_are_kept_and_removed() {
        let path = file("keep");
        assert_eq!(Presets::load(&path).unwrap(), Presets::default());
        let project = templates().remove(0).2;
        change(&path, |p| {
            p.with_theme(" My  evening ", &words(" one \n\n two"))
        })
        .unwrap();
        // As if from another window, which does not know about the first one.
        change(&path, |p| p.with_start("Night", &project)).unwrap();
        let kept = Presets::load(&path).unwrap();
        assert_eq!(kept.themes[0].name, "My evening");
        assert_eq!(kept.themes[0].text, "one\ntwo");
        assert_eq!(kept.starts[0].project.name, "Night");
        assert_eq!(kept.starts[0].project.tones, project.tones);
        assert!(kept.has(Kind::Start, "night ") && !kept.has(Kind::Theme, "night"));
        change(&path, |p| Ok(p.without(Kind::Start, "Night"))).unwrap();
        let kept = Presets::load(&path).unwrap();
        assert!(kept.starts.is_empty() && kept.themes.len() == 1);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_same_name_replaces_and_there_is_a_limit() {
        let mut p = Presets::default();
        for i in 0..MOST {
            p = p.with_theme(&format!("Theme {i}"), &words("a")).unwrap();
        }
        assert!(p.with_theme("One more", &words("a")).is_err());
        let p = p.with_theme("theme 3", &words("b")).unwrap();
        assert_eq!(p.themes.len(), MOST);
        assert_eq!(
            (p.themes[3].name.as_str(), p.themes[3].text.as_str()),
            ("theme 3", "b")
        );
    }

    #[test]
    fn names_and_sentences_must_be_there() {
        let p = Presets::default();
        assert!(p.with_theme("  ", &words("a")).is_err());
        assert!(p.with_theme("Name", &words(" \n ")).is_err());
        assert!(p.with_start("\t", &Project::default()).is_err());
        let long = tidy(&"å b ".repeat(100));
        assert!(long.chars().count() <= MAX_NAME_CHARS && !long.ends_with(' '));
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_an_unreadable_one_is_left_alone() {
        let path = file("damaged");
        let broken = r#"{"themes": [{"name""#;
        std::fs::write(&path, broken).unwrap();
        let add = || change(&path, |p| p.with_theme("A", &words("a")));
        let message = add().unwrap_err().to_string();
        assert!(!path.exists(), "nothing is written over it");
        let aside = message.split("kept as ").nth(1).unwrap();
        let aside = aside.split(", and new").next().unwrap();
        assert_eq!(std::fs::read_to_string(aside).unwrap(), broken);
        std::fs::remove_file(aside).unwrap();
        assert_eq!(add().unwrap().themes.len(), 1, "the next try works");
        std::fs::remove_file(&path).unwrap();
        // A folder with that name cannot be read as a file.
        std::fs::create_dir(&path).unwrap();
        assert!(add().is_err());
        assert!(path.is_dir());
        std::fs::remove_dir(path).unwrap();
    }
}

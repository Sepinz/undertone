//! What the app remembers about itself, apart from any project.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub night: bool,
    /// Choosing a sleep timer also switches to the night look.
    pub night_with_sleep: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            night: false,
            night_with_sleep: true,
        }
    }
}

impl Settings {
    /// Missing or damaged settings are not worth a message: the defaults work.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(path, text).context("Could not remember your settings")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_remembered_and_damage_is_harmless() {
        let path = std::env::temp_dir().join(format!("undertone-set-{}.json", std::process::id()));
        assert_eq!(Settings::load(&path), Settings::default());
        let chosen = Settings {
            night: true,
            night_with_sleep: false,
        };
        chosen.save(&path).unwrap();
        assert_eq!(Settings::load(&path), chosen);
        for damaged in ["{ no", "[]", ""] {
            std::fs::write(&path, damaged).unwrap();
            assert_eq!(Settings::load(&path), Settings::default());
        }
        std::fs::write(&path, r#"{"night":true}"#).unwrap();
        assert!(Settings::load(&path).night_with_sleep);
        std::fs::remove_file(path).unwrap();
    }
}

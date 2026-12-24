//! What the app remembers about itself, apart from any project.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Any stronger and it would be in the way of work.
pub const MAX_VEIL: u8 = 30;
pub const MIN_VEIL: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub night: bool,
    /// Choosing a sleep timer also switches to the night look.
    pub night_with_sleep: bool,
    /// How strong the picture is when it lies over the screen, in percent.
    pub veil: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            night: false,
            night_with_sleep: true,
            veil: 10,
        }
    }
}

impl Settings {
    /// Missing or damaged settings are not worth a message: the defaults work.
    pub fn load(path: &Path) -> Self {
        let kept: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            veil: kept.veil.clamp(MIN_VEIL, MAX_VEIL),
            ..kept
        }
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
            veil: 20,
        };
        chosen.save(&path).unwrap();
        assert_eq!(Settings::load(&path), chosen);
        for damaged in ["{ no", "[]", ""] {
            std::fs::write(&path, damaged).unwrap();
            assert_eq!(Settings::load(&path), Settings::default());
        }
        std::fs::write(&path, r#"{"night":true}"#).unwrap();
        assert!(Settings::load(&path).night_with_sleep);
        std::fs::write(&path, r#"{"veil":100}"#).unwrap();
        assert_eq!(Settings::load(&path).veil, MAX_VEIL);
        std::fs::remove_file(path).unwrap();
    }
}

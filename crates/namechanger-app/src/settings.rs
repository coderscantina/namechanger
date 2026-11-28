//! The app's settings in `<data dir>/settings.toml`: theme, language and accent. Keys the app
//! does not know are kept when it saves, so other front ends can add their own.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;
use crate::theme::AccentId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageChoice {
    #[default]
    System,
    En,
    De,
}

impl LanguageChoice {
    pub fn resolve(self) -> Language {
        match self {
            Self::System => Language::system(),
            Self::En => Language::En,
            Self::De => Language::De,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub language: LanguageChoice,
    pub accent: AccentId,
}

impl Settings {
    fn path() -> Option<PathBuf> {
        namechanger_fs::data_dir().map(|dir| dir.join("settings.toml"))
    }

    /// The saved settings, or the defaults when there are none or they don't parse.
    pub fn load() -> Self {
        Self::path().map_or_else(Self::default, |path| Self::load_from(&path))
    }

    fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(source) => toml::from_str(&source).unwrap_or_else(|error| {
                eprintln!("{}: {error}", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Writes the settings, keeping keys the app does not own. Failures are printed: a setting
    /// that does not stick is no reason to stop the user.
    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        if let Err(error) = self.save_to(&path) {
            eprintln!("cannot save {}: {error}", path.display());
        }
    }

    fn save_to(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut table: toml::Table = std::fs::read_to_string(path)
            .ok()
            .and_then(|source| toml::from_str(&source).ok())
            .unwrap_or_default();
        let ours: toml::Table = toml::Table::try_from(self)?;
        table.extend(ours);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string(&table)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_other_keys_and_round_trips() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "cli_color = false\ntheme = \"light\"\n").expect("write");
        let settings = Settings {
            theme: ThemeChoice::Dark,
            language: LanguageChoice::De,
            accent: AccentId::Lime,
        };
        settings.save_to(&path).expect("save");
        assert_eq!(Settings::load_from(&path), settings);
        let saved = std::fs::read_to_string(&path).expect("read");
        assert!(saved.contains("cli_color = false"), "{saved}");
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            Settings::load_from(&dir.path().join("none.toml")),
            Settings::default()
        );
    }
}

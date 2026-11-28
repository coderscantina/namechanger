//! The settings in `<data dir>/settings.toml` that change names, so a preset gives the same
//! names in the app and the CLI. The app keeps its own keys (theme, language, ...) in the same
//! file; they are ignored here.

use std::io;
use std::path::{Path, PathBuf};

use namechanger_core::names::DEFAULT_DOUBLE_EXTENSIONS;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamingSettings {
    /// Double extensions kept whole, lowercase without the leading dot (`tar.gz`).
    pub double_extensions: Vec<String>,
}

impl Default for NamingSettings {
    fn default() -> Self {
        Self {
            double_extensions: DEFAULT_DOUBLE_EXTENSIONS.map(str::to_owned).to_vec(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Invalid {
        path: PathBuf,
        source: toml::de::Error,
    },
}

/// The settings file of a data dir.
pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.toml")
}

impl NamingSettings {
    /// Reads the naming keys of `<data_dir>/settings.toml`. A missing file or key gives the
    /// default.
    pub fn load(data_dir: &Path) -> Result<Self, SettingsError> {
        let path = settings_path(data_dir);
        match std::fs::read_to_string(&path) {
            Ok(source) => {
                toml::from_str(&source).map_err(|source| SettingsError::Invalid { path, source })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(SettingsError::Io { path, source }),
        }
    }

    /// Normalizes an entry of the double extension list: lowercase, no leading dot or spaces.
    /// `None` when nothing is left or it has no inner dot.
    pub fn double_extension(text: &str) -> Option<String> {
        let text = text.trim().trim_start_matches('.').to_lowercase();
        let valid = text.contains('.')
            && !text.ends_with('.')
            && !text.contains("..")
            && !text.contains(['/', ' ']);
        valid.then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_naming_keys_of_the_app_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            NamingSettings::load(dir.path()).expect("load"),
            NamingSettings::default()
        );
        std::fs::write(
            settings_path(dir.path()),
            "theme = \"dark\"\ndouble_extensions = [\"nfo.txt\"]\n\n[import]\nhidden = true\n",
        )
        .expect("write");
        assert_eq!(
            NamingSettings::load(dir.path())
                .expect("load")
                .double_extensions,
            ["nfo.txt"]
        );
        std::fs::write(settings_path(dir.path()), "double_extensions = 3\n").expect("write");
        assert!(matches!(
            NamingSettings::load(dir.path()),
            Err(SettingsError::Invalid { .. })
        ));
    }

    #[test]
    fn double_extensions_are_normalized() {
        let normalize = NamingSettings::double_extension;
        assert_eq!(normalize(" .TAR.GZ "), Some("tar.gz".into()));
        assert_eq!(normalize("zip"), None);
        assert_eq!(normalize("a..b"), None);
        assert_eq!(normalize("tar."), None);
    }
}

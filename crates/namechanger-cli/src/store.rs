//! The shared data dir: presets, naming settings and the journal, the same ones the app uses.

use std::path::PathBuf;

use namechanger_fs::{DATA_DIR_ENV, Journal, NamingSettings, data_dir, presets};

use crate::error::{Error, Result};

pub fn dir() -> Result<PathBuf> {
    data_dir().ok_or_else(|| Error::new(format!("no data directory, set {DATA_DIR_ENV}")))
}

pub fn presets_dir() -> Result<PathBuf> {
    Ok(presets::folder(&dir()?))
}

/// The double extensions the app's settings keep whole, so names match the app's. The
/// defaults when there is no data dir.
pub fn naming() -> Result<NamingSettings> {
    match data_dir() {
        Some(dir) => Ok(NamingSettings::load(&dir)?),
        None => Ok(NamingSettings::default()),
    }
}

pub fn journal() -> Result<Journal> {
    Ok(Journal::open(&dir()?)?)
}

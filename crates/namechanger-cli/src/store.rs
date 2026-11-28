//! The shared data dir: presets and the journal, the same ones the app uses.

use std::path::PathBuf;

use namechanger_fs::{DATA_DIR_ENV, Journal, data_dir};

use crate::error::{Error, Result};

pub fn dir() -> Result<PathBuf> {
    data_dir().ok_or_else(|| Error::new(format!("no data directory, set {DATA_DIR_ENV}")))
}

pub fn presets_dir() -> Result<PathBuf> {
    Ok(dir()?.join("presets"))
}

pub fn journal() -> Result<Journal> {
    Ok(Journal::open(&dir()?)?)
}

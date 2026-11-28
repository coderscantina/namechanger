//! `namechanger presets`, and how a `--preset` argument finds its file. The store itself is
//! `namechanger_fs::presets`, shared with the app.

use std::path::Path;
use std::process::ExitCode;

use namechanger_core::Preset;
use namechanger_fs::presets::{self as store, StoreError};

use crate::cli::PresetsCommand;
use crate::error::{Error, Result};
use crate::store::presets_dir;

pub fn run(command: PresetsCommand) -> Result<ExitCode> {
    match command {
        PresetsCommand::List => list()?,
        PresetsCommand::Show { name } => print!("{}", load(&name)?.to_toml()),
        PresetsCommand::Export { name, file, force } => {
            let preset = load(&name)?;
            if !force && file.exists() {
                return Err(exists(&file));
            }
            store::export(&file, &preset)?;
            println!("Exported to {}", file.display());
        }
        PresetsCommand::Import { file, force } => {
            match store::import(&presets_dir()?, &file, force) {
                Ok((name, path)) => println!("Imported \"{name}\" to {}", path.display()),
                Err(StoreError::Exists { path }) => return Err(exists(&path)),
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn exists(path: &Path) -> Error {
    Error::new(format!(
        "{} exists, use --force to replace it",
        path.display()
    ))
}

/// A path when `spec` has a separator or ends in `.toml`, else a saved preset by file name or
/// by its `name`, ignoring case.
pub fn load(spec: &str) -> Result<Preset> {
    if spec.contains(std::path::MAIN_SEPARATOR) || spec.ends_with(".toml") {
        return Ok(store::read(Path::new(spec))?);
    }
    let folder = presets_dir()?;
    let direct = store::path_of(&folder, spec);
    if direct.is_file() {
        return Ok(store::read(&direct)?);
    }
    store::list(&folder)
        .into_iter()
        .find(|saved| saved.error.is_none() && saved.name.eq_ignore_ascii_case(spec))
        .map(|saved| store::read(&saved.path))
        .transpose()?
        .ok_or_else(|| {
            Error::new(format!(
                "no preset named \"{spec}\", see `namechanger presets list`"
            ))
        })
}

fn list() -> Result<()> {
    let folder = presets_dir()?;
    let saved = store::list(&folder);
    if saved.is_empty() {
        println!("No presets in {}", folder.display());
    }
    for saved in saved {
        match saved.error {
            None => {
                let file = saved.path.file_name().unwrap_or_default().to_string_lossy();
                println!("{}  ({file})", saved.name);
            }
            Some(error) => eprintln!("{error}"),
        }
    }
    Ok(())
}

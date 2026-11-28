//! `namechanger presets`, and how a `--preset` argument finds its file.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use namechanger_core::Preset;

use crate::cli::PresetsCommand;
use crate::error::{Error, Result};
use crate::store;

pub fn run(command: PresetsCommand) -> Result<ExitCode> {
    match command {
        PresetsCommand::List => list()?,
        PresetsCommand::Show { name } => print!("{}", load(&name)?.to_toml()),
        PresetsCommand::Export { name, file, force } => {
            write_new(&file, &load(&name)?.to_toml(), force)?;
            println!("Exported to {}", file.display());
        }
        PresetsCommand::Import { file, force } => import(&file, force)?,
    }
    Ok(ExitCode::SUCCESS)
}

/// A path when `spec` has a separator or ends in `.toml`, else a saved preset by file name or
/// by its `name`, ignoring case.
pub fn load(spec: &str) -> Result<Preset> {
    if spec.contains(std::path::MAIN_SEPARATOR) || spec.ends_with(".toml") {
        return read(Path::new(spec));
    }
    let direct = store::presets_dir()?.join(format!("{}.toml", slug(spec)));
    if direct.is_file() {
        return read(&direct);
    }
    saved()?
        .into_iter()
        .find_map(|(_, preset)| preset.ok().filter(|p| p.name.eq_ignore_ascii_case(spec)))
        .ok_or_else(|| {
            Error::new(format!(
                "no preset named \"{spec}\", see `namechanger presets list`"
            ))
        })
}

fn read(path: &Path) -> Result<Preset> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    Preset::from_toml(&source).map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

/// Every `*.toml` in the presets dir, by path, with how it parsed. A missing dir is empty.
fn saved() -> Result<Vec<(PathBuf, Result<Preset>)>> {
    let dir = store::presets_dir()?;
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|path| {
            let preset = read(&path);
            (path, preset)
        })
        .collect())
}

fn list() -> Result<()> {
    let presets = saved()?;
    if presets.is_empty() {
        println!("No presets in {}", store::presets_dir()?.display());
    }
    for (path, preset) in presets {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        match preset {
            Ok(preset) => println!("{}  ({file})", preset.name),
            Err(error) => eprintln!("{error}"),
        }
    }
    Ok(())
}

fn import(file: &Path, force: bool) -> Result<()> {
    let mut preset = read(file)?;
    if preset.name.is_empty() {
        preset.name = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .ok_or_else(|| Error::new("the preset has no name"))?;
    }
    let dir = store::presets_dir()?;
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(format!("{}.toml", slug(&preset.name)));
    write_new(&target, &preset.to_toml(), force)?;
    println!("Imported \"{}\" to {}", preset.name, target.display());
    Ok(())
}

fn write_new(path: &Path, contents: &str, force: bool) -> Result<()> {
    if !force && path.exists() {
        return Err(Error::new(format!(
            "{} exists, use --force to replace it",
            path.display()
        )));
    }
    std::fs::write(path, contents)
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

/// The file name for a preset name: lowercase letters and digits, runs of anything else become
/// one `-`.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "preset".to_owned()
    } else {
        slug.to_owned()
    }
}

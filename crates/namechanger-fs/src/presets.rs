//! Saved presets in `<data dir>/presets/<slug>.toml`, one file per preset, shared by the app
//! and the CLI. Every call reads the folder afresh, so presets one of them saved show up in the
//! other.

use std::io;
use std::path::{Path, PathBuf};

use namechanger_core::{Preset, RuleList};

/// One `*.toml` in the presets folder.
#[derive(Clone, Debug)]
pub struct Saved {
    pub path: PathBuf,
    /// The preset's `name`, or the file stem when it has none or does not parse.
    pub name: String,
    /// Why the file does not load, for a row that cannot be applied.
    pub error: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {message}", path.display())]
    Invalid { path: PathBuf, message: String },
    /// [`import`] without `replace` found a preset of the same name.
    #[error("{} exists", path.display())]
    Exists { path: PathBuf },
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_owned(),
        source,
    }
}

/// The presets folder of a data dir.
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("presets")
}

/// Every preset in `folder`, sorted by name ignoring case. A missing folder is empty.
pub fn list(folder: &Path) -> Vec<Saved> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut saved: Vec<Saved> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .map(|path| {
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            match read(&path) {
                Ok(preset) if !preset.name.is_empty() => Saved {
                    path,
                    name: preset.name,
                    error: None,
                },
                Ok(_) => Saved {
                    path,
                    name: stem,
                    error: None,
                },
                Err(error) => Saved {
                    path,
                    name: stem,
                    error: Some(error.to_string()),
                },
            }
        })
        .collect();
    saved.sort_by_cached_key(|saved| (saved.name.to_lowercase(), saved.path.clone()));
    saved
}

/// Reads one preset file, anywhere.
pub fn read(path: &Path) -> Result<Preset, StoreError> {
    let source = std::fs::read_to_string(path).map_err(io_error(path))?;
    Preset::from_toml(&source).map_err(|error| StoreError::Invalid {
        path: path.to_owned(),
        message: error.to_string(),
    })
}

/// Saves `rules` as `name`, replacing a preset of the same file name. Returns its path.
pub fn save(folder: &Path, name: &str, rules: &RuleList) -> Result<PathBuf, StoreError> {
    std::fs::create_dir_all(folder).map_err(io_error(folder))?;
    let path = path_of(folder, name);
    let preset = Preset {
        name: name.to_owned(),
        rules: rules.clone(),
    };
    std::fs::write(&path, preset.to_toml()).map_err(io_error(&path))?;
    Ok(path)
}

/// Gives the preset at `path` a new name, moving it to the new name's file. Returns the new
/// path.
pub fn rename(folder: &Path, path: &Path, name: &str) -> Result<PathBuf, StoreError> {
    let preset = read(path)?;
    let target = save(folder, name, &preset.rules)?;
    if target != path {
        std::fs::remove_file(path).map_err(io_error(path))?;
    }
    Ok(target)
}

/// Saves a copy of the preset at `path` under `base`, or `base 2`, `base 3`, ... whichever is
/// free. Returns the copy's path.
pub fn duplicate(folder: &Path, path: &Path, base: &str) -> Result<PathBuf, StoreError> {
    let preset = read(path)?;
    save(folder, &free_name(folder, base), &preset.rules)
}

/// Removes the preset at `path` and returns its file contents, so the delete can be undone
/// with [`restore`].
pub fn delete(path: &Path) -> Result<String, StoreError> {
    let contents = std::fs::read_to_string(path).map_err(io_error(path))?;
    std::fs::remove_file(path).map_err(io_error(path))?;
    Ok(contents)
}

/// Writes back a file [`delete`] removed.
pub fn restore(path: &Path, contents: &str) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::write(path, contents).map_err(io_error(path))
}

/// Writes a preset file outside the folder, for sharing.
pub fn export(path: &Path, preset: &Preset) -> Result<(), StoreError> {
    std::fs::write(path, preset.to_toml()).map_err(io_error(path))
}

/// Copies a preset file into the folder under its `name`, or the file stem when it has none.
/// A preset of the same name is replaced only with `replace`. Returns the saved name and path.
pub fn import(folder: &Path, file: &Path, replace: bool) -> Result<(String, PathBuf), StoreError> {
    let mut preset = read(file)?;
    if preset.name.is_empty() {
        preset.name = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "preset".to_owned());
    }
    if !replace && exists(folder, &preset.name, None) {
        return Err(StoreError::Exists {
            path: path_of(folder, &preset.name),
        });
    }
    let path = save(folder, &preset.name, &preset.rules)?;
    Ok((preset.name, path))
}

/// `base`, or `base 2`, `base 3`, ... whichever has no file in `folder` yet.
pub fn free_name(folder: &Path, base: &str) -> String {
    let taken = |name: &str| path_of(folder, name).exists();
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|counter| format!("{base} {counter}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// Whether a preset of this name would replace the file at a path other than `except`.
pub fn exists(folder: &Path, name: &str, except: Option<&Path>) -> bool {
    let path = path_of(folder, name);
    path.exists() && except != Some(path.as_path())
}

/// Where a preset of this name is saved in `folder`.
pub fn path_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{}.toml", slug(name)))
}

/// The file name for a preset name: lowercase letters and digits, runs of anything else become
/// one `-`.
pub fn slug(name: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_core::PartKind;
    use namechanger_core::rules::{Part, TextPart};

    fn rules(text: &str) -> RuleList {
        let mut rules = RuleList::default();
        rules
            .parts
            .insert(0, Part::new(PartKind::Text(TextPart { text: text.into() })));
        rules
    }

    #[test]
    fn slugs_fold_case_and_punctuation() {
        assert_eq!(slug("Photos by date"), "photos-by-date");
        assert_eq!(slug("  Ärger & Co. "), "ärger-co");
        assert_eq!(slug("!!!"), "preset");
    }

    #[test]
    fn save_rename_delete_and_restore() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = folder(dir.path());
        let path = save(&folder, "Holiday", &rules("Holiday ")).expect("save");
        assert_eq!(path, folder.join("holiday.toml"));
        std::fs::write(
            folder.join("broken.toml"),
            "schema = 1\n[[part]]\nkind = \"nope\"\n",
        )
        .expect("write");
        let names: Vec<_> = list(&folder)
            .into_iter()
            .map(|s| (s.name, s.error.is_some()))
            .collect();
        assert_eq!(
            names,
            [("broken".to_owned(), true), ("Holiday".to_owned(), false)]
        );

        let renamed = rename(&folder, &path, "Trip").expect("rename");
        assert!(!path.exists());
        assert_eq!(read(&renamed).expect("read").name, "Trip");
        assert_eq!(read(&renamed).expect("read").rules, rules("Holiday "));

        let contents = delete(&renamed).expect("delete");
        assert!(!renamed.exists());
        restore(&renamed, &contents).expect("restore");
        assert_eq!(read(&renamed).expect("read").name, "Trip");
    }

    #[test]
    fn free_names_count_up() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = folder(dir.path());
        assert_eq!(free_name(&folder, "Trip copy"), "Trip copy");
        let trip = save(&folder, "Trip", &rules("a")).expect("save");
        duplicate(&folder, &trip, "Trip copy").expect("duplicate");
        assert_eq!(free_name(&folder, "Trip copy"), "Trip copy 2");
        let copy = duplicate(&folder, &trip, "Trip copy").expect("duplicate");
        assert_eq!(read(&copy).expect("read").name, "Trip copy 2");
        assert!(exists(&folder, "trip COPY", None));
        assert!(!exists(
            &folder,
            "Trip copy",
            Some(&folder.join("trip-copy.toml"))
        ));
    }

    #[test]
    fn import_and_export_round_trip() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = folder(dir.path());
        let file = dir.path().join("Shared one.toml");
        export(
            &file,
            &Preset {
                name: String::new(),
                rules: rules("x"),
            },
        )
        .expect("export");
        let (name, path) = import(&folder, &file, false).expect("import");
        assert_eq!(name, "Shared one");
        assert_eq!(path, folder.join("shared-one.toml"));
        assert_eq!(read(&path).expect("read").rules, rules("x"));
        assert!(matches!(
            import(&folder, &file, false),
            Err(StoreError::Exists { .. })
        ));
        import(&folder, &file, true).expect("replace");
    }
}

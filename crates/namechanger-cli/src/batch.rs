//! Paths in, a sorted list of items out.

use std::collections::HashSet;
use std::path::PathBuf;

use namechanger_core::Item;
use namechanger_fs::{SortBy, import, sort};
use namechanger_meta::CancelToken;

use crate::cli::ImportArgs;
use crate::error::{Error, Result};

/// Imports `paths` and sorts them. Any path that cannot be read fails the whole run, so a typo
/// never renames a smaller batch than intended.
pub fn import_sorted(paths: &[PathBuf], args: &ImportArgs, by: SortBy) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let report = import(
        paths,
        args.options(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )?;
    if !report.errors.is_empty() {
        let lines: Vec<String> = report.errors.iter().map(ToString::to_string).collect();
        return Err(Error::new(lines.join("\n")));
    }
    sort(&mut items, by, false);
    Ok(items)
}

//! `namechanger rename`: import, filter, compose, then print the plan or apply it.

use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::{Composer, Context, Field, Folders, Item, RowResult, Status, build_plan};
use namechanger_fs::{ApplyOptions, Condition, Journal, filter, filter_fields, folder};
use namechanger_meta::{CancelToken, Meta};
use serde::Serialize;

use crate::batch::import_sorted;
use crate::cli::RenameArgs;
use crate::error::{Error, Result};
use crate::out::Style;
use crate::{presets, reasons, recover, store};

pub fn run(args: RenameArgs) -> Result<ExitCode> {
    let preset = presets::load(&args.preset)?;
    let journal = if args.apply {
        let journal = store::journal()?;
        recover::resolve(&journal, &args.recover)?;
        Some(journal)
    } else {
        None
    };

    let items = import_sorted(&args.paths, &args.import, args.sort.into())?;
    let meta = Meta::new();
    let items = narrow(items, &args.filters.conditions(), &meta)?;
    let composer = Composer::new(&preset.rules);
    load(&meta, &items, composer.fields())?;
    let folders = folders_of(&items)?;
    let mut context = Context::new(Timestamp::now(), TimeZone::system());
    context.extensions.double = store::naming()?.double_extensions;
    let rows = composer.preview(&items, &meta, &folders, &context);
    let rule_errors: Vec<String> = composer.errors().iter().map(reasons::rule_error).collect();

    let mut out = BufWriter::new(std::io::stdout().lock());
    let style = Style::stdout();
    if args.json {
        write_json_rows(&mut out, &items, &rows)?;
    } else {
        write_rows(&mut out, &items, &rows, &rule_errors, args.all, style)?;
    }

    let counts = Counts::of(&rows, rule_errors);
    let applied = match journal {
        Some(journal) if counts.conflicts == 0 => {
            Some(apply(&journal, &items, &rows, &folders, &preset.to_toml())?)
        }
        _ => None,
    };

    if args.json {
        write_json_summary(&mut out, &counts, applied.as_ref())?;
    } else {
        write_summary(&mut out, &counts, args.apply, applied.as_ref(), style)?;
    }
    out.flush()?;
    if args.apply && counts.conflicts > 0 {
        eprintln!(
            "namechanger: {} rows are in conflict, nothing was renamed",
            counts.conflicts
        );
    }
    Ok(if counts.conflicts > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Keeps the items the filters let through. Filtered-out items stay in the folder entries
/// `folders_of` reads, so a rename onto one of them is still a conflict.
fn narrow(items: Vec<Item>, conditions: &[Condition], meta: &Meta) -> Result<Vec<Item>> {
    if conditions.is_empty() {
        return Ok(items);
    }
    load(meta, &items, &filter_fields(conditions))?;
    let mut keep = vec![false; items.len()];
    for index in filter(&items, conditions, meta).kept {
        keep[index] = true;
    }
    Ok(items
        .into_iter()
        .zip(keep)
        .filter_map(|(item, keep)| keep.then_some(item))
        .collect())
}

/// Fills the metadata cache in parallel, so composing is served from it.
fn load(meta: &Meta, items: &[Item], fields: &[Field]) -> Result<()> {
    if items.is_empty() || fields.is_empty() {
        return Ok(());
    }
    meta.load(items, fields, &CancelToken::new(), &|_| {})?;
    Ok(())
}

fn folders_of(items: &[Item]) -> Result<Folders> {
    let mut folders = HashMap::new();
    for parent in items.iter().filter_map(|item| item.path.parent()) {
        if !folders.contains_key(parent) {
            let entry = folder(parent)
                .map_err(|error| Error::new(format!("{}: {error}", parent.display())))?;
            folders.insert(parent.to_owned(), entry);
        }
    }
    Ok(folders)
}

struct Applied {
    items: u64,
    /// `None` when no row changed, so no entry was written.
    journal: Option<String>,
}

fn apply(
    journal: &Journal,
    items: &[Item],
    rows: &[RowResult],
    folders: &Folders,
    preset: &str,
) -> Result<Applied> {
    let id = journal.new_id();
    let plan = build_plan(items, rows, folders, &id)?;
    let report = journal
        .apply(&id, items, &plan, preset, &ApplyOptions::default())
        .map_err(|error| match error {
            namechanger_fs::Error::Stopped { ref id, .. } => Error::new(format!(
                "{error}\nroll back what ran with `namechanger undo {id}`"
            )),
            other => other.into(),
        })?;
    Ok(Applied {
        items: report.items,
        journal: (!plan.is_empty()).then_some(id),
    })
}

struct Counts {
    files: usize,
    renamed: usize,
    unchanged: usize,
    warnings: usize,
    conflicts: usize,
    rule_errors: Vec<String>,
}

impl Counts {
    fn of(rows: &[RowResult], rule_errors: Vec<String>) -> Self {
        let mut counts = Self {
            files: rows.len(),
            renamed: 0,
            unchanged: 0,
            warnings: 0,
            conflicts: 0,
            rule_errors,
        };
        for row in rows {
            match (row.status(), row.is_renamed()) {
                (Status::Conflict, _) => counts.conflicts += 1,
                (_, true) => counts.renamed += 1,
                (_, false) => counts.unchanged += 1,
            }
            counts.warnings += usize::from(row.status() == Status::Warning);
        }
        counts
    }
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Unchanged => "unchanged",
        Status::Renamed => "renamed",
        Status::Warning => "warning",
        Status::Conflict => "conflict",
    }
}

fn write_rows(
    out: &mut impl Write,
    items: &[Item],
    rows: &[RowResult],
    rule_errors: &[String],
    all: bool,
    style: Style,
) -> Result<()> {
    for error in rule_errors {
        writeln!(out, "{} {error}", style.red("rule error:"))?;
    }
    let cwd = std::env::current_dir().ok();
    for (item, row) in items.iter().zip(rows) {
        let status = row.status();
        if status == Status::Unchanged && !all {
            continue;
        }
        let label = format!("{:<9}", status_name(status));
        let label = match status {
            Status::Renamed => style.green(&label),
            Status::Warning => style.yellow(&label),
            Status::Conflict => style.red(&label),
            Status::Unchanged => style.dim(&label),
        };
        let old = shown(&item.path, cwd.as_deref());
        writeln!(out, "{label} {old} -> {}", row.name())?;
        for conflict in row.conflicts() {
            writeln!(out, "          {}", style.red(&reasons::conflict(conflict)))?;
        }
        for warning in row.warnings() {
            writeln!(
                out,
                "          {}",
                style.yellow(&reasons::warning(warning))
            )?;
        }
    }
    Ok(())
}

fn write_summary(
    out: &mut impl Write,
    counts: &Counts,
    apply: bool,
    applied: Option<&Applied>,
    style: Style,
) -> Result<()> {
    writeln!(
        out,
        "{}",
        style.bold(&format!(
            "{} files: {} to rename, {} unchanged, {} with warnings, {} in conflict",
            counts.files, counts.renamed, counts.unchanged, counts.warnings, counts.conflicts
        ))
    )?;
    match applied {
        Some(applied) if applied.journal.is_some() => writeln!(
            out,
            "Renamed {} items. Undo with `namechanger undo`.",
            applied.items
        )?,
        Some(_) => writeln!(out, "Nothing to rename.")?,
        None if counts.conflicts > 0 => writeln!(out, "Fix the conflicts before applying.")?,
        None if !apply => writeln!(out, "Dry run, nothing changed. Add --apply to rename.")?,
        None => {}
    }
    Ok(())
}

#[derive(Serialize)]
struct JsonRow<'a> {
    path: String,
    name: &'a str,
    status: &'static str,
    warnings: Vec<String>,
    conflicts: Vec<String>,
}

#[derive(Serialize)]
struct JsonSummary<'a> {
    summary: JsonCounts<'a>,
}

#[derive(Serialize)]
struct JsonCounts<'a> {
    files: usize,
    renamed: usize,
    unchanged: usize,
    warnings: usize,
    conflicts: usize,
    rule_errors: &'a [String],
    applied: bool,
    journal: Option<&'a str>,
}

fn write_json_rows(out: &mut impl Write, items: &[Item], rows: &[RowResult]) -> Result<()> {
    for (item, row) in items.iter().zip(rows) {
        let line = JsonRow {
            path: item.path.to_string_lossy().into_owned(),
            name: row.name(),
            status: status_name(row.status()),
            warnings: row.warnings().iter().map(reasons::warning).collect(),
            conflicts: row.conflicts().iter().map(reasons::conflict).collect(),
        };
        serde_json::to_writer(&mut *out, &line)?;
        writeln!(out)?;
    }
    Ok(())
}

fn write_json_summary(
    out: &mut impl Write,
    counts: &Counts,
    applied: Option<&Applied>,
) -> Result<()> {
    let line = JsonSummary {
        summary: JsonCounts {
            files: counts.files,
            renamed: counts.renamed,
            unchanged: counts.unchanged,
            warnings: counts.warnings,
            conflicts: counts.conflicts,
            rule_errors: &counts.rule_errors,
            applied: applied.is_some(),
            journal: applied.and_then(|applied| applied.journal.as_deref()),
        },
    };
    serde_json::to_writer(&mut *out, &line)?;
    writeln!(out)?;
    Ok(())
}

/// The path relative to the working directory when it lies below it.
fn shown(path: &Path, cwd: Option<&Path>) -> String {
    cwd.and_then(|cwd| path.strip_prefix(cwd).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

//! `namechanger history`, `undo` and `redo`, over the journal the app shares.

use std::process::ExitCode;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_fs::{ApplyOptions, Entry, EntryKind, EntryState, Outcome};

use crate::cli::{RecoverArgs, UndoArgs};
use crate::error::Result;
use crate::{recover, store};

pub fn list() -> Result<ExitCode> {
    let entries = store::journal()?.history()?;
    if entries.is_empty() {
        println!("No history yet.");
    }
    for entry in entries {
        let state = match &entry.state {
            EntryState::Complete => "complete".to_owned(),
            EntryState::Stopped { step, error } => format!("stopped before step {step}: {error}"),
            EntryState::Interrupted { done } => {
                format!("interrupted after {done} of {} items", entry.items)
            }
        };
        let can = match (entry.undoable, entry.redoable) {
            (true, _) => "  can undo",
            (_, true) => "  can redo",
            _ => "",
        };
        println!(
            "{}  {}  {:<22} {:>6} items  {state}{can}",
            entry.id,
            time(entry.created),
            kind(&entry.kind),
            entry.items
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub fn undo(args: UndoArgs) -> Result<ExitCode> {
    let journal = store::journal()?;
    recover::resolve(&journal, &args.recover)?;
    let outcome = journal.undo(args.id.as_deref(), &ApplyOptions::default())?;
    report("Undone", &outcome)
}

pub fn redo(args: RecoverArgs) -> Result<ExitCode> {
    let journal = store::journal()?;
    recover::resolve(&journal, &args)?;
    let outcome = journal.redo(None, &ApplyOptions::default())?;
    report("Redone", &outcome)
}

/// Exit 1 when some renames were skipped, since the tree is then only partly restored.
fn report(verb: &str, outcome: &Outcome) -> Result<ExitCode> {
    println!("{verb}: {} renames, entry {}.", outcome.done, outcome.id);
    for failure in &outcome.skipped {
        eprintln!("skipped: {failure}");
    }
    Ok(if outcome.skipped.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn kind(kind: &EntryKind) -> String {
    match kind {
        EntryKind::Apply => "apply".into(),
        EntryKind::Undo { of } => format!("undo of {of}"),
        EntryKind::Redo { of } => format!("redo of {of}"),
    }
}

/// `apply 20261128-101500-000001 (12 items)`, for messages about one entry.
pub fn describe(entry: &Entry) -> String {
    let what = match entry.kind {
        EntryKind::Apply => "apply",
        EntryKind::Undo { .. } => "undo",
        EntryKind::Redo { .. } => "redo",
    };
    format!("{what} {} ({} items)", entry.id, entry.items)
}

/// Local time to the second.
pub fn time(timestamp: Timestamp) -> String {
    TimeZone::system()
        .to_datetime(timestamp)
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}

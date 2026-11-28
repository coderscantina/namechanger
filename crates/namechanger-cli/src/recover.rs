//! Interrupted applies found in the journal, resolved before anything else applies.

use std::io::{BufRead, IsTerminal, Write};

use clap::ValueEnum;
use namechanger_fs::{ApplyOptions, Entry, EntryState, Journal, Recovery};

use crate::cli::RecoverArgs;
use crate::error::{Error, Result};
use crate::history::{describe, time};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Recover {
    /// Put back the renames that ran
    Rollback,
    /// Run the renames that did not
    Finish,
}

impl From<Recover> for Recovery {
    fn from(choice: Recover) -> Self {
        match choice {
            Recover::Rollback => Self::Rollback,
            Recover::Finish => Self::Finish,
        }
    }
}

/// Resolves every interrupted entry with `args.recover`, or by asking on a terminal. Without
/// either it fails and names the flag.
pub fn resolve(journal: &Journal, args: &RecoverArgs) -> Result<()> {
    for entry in journal.pending_recovery()? {
        let how = match args.recover {
            Some(choice) => choice.into(),
            None if std::io::stdin().is_terminal() => ask(&entry)?,
            None => {
                return Err(Error::new(format!(
                    "{}, rerun with --recover rollback or --recover finish",
                    interrupted(&entry)
                )));
            }
        };
        let outcome = journal.recover(&entry.id, how, &ApplyOptions::default())?;
        let verb = match how {
            Recovery::Rollback => "Rolled back",
            Recovery::Finish => "Finished",
        };
        eprintln!("{verb} {}.", describe(&entry));
        for failure in &outcome.skipped {
            eprintln!("  skipped: {failure}");
        }
    }
    Ok(())
}

fn ask(entry: &Entry) -> Result<Recovery> {
    let mut stdin = std::io::stdin().lock();
    loop {
        eprint!(
            "{} ({}). [r]oll back, [f]inish or [q]uit? ",
            interrupted(entry),
            time(entry.created)
        );
        std::io::stderr().flush()?;
        let mut line = String::new();
        if stdin.read_line(&mut line)? == 0 {
            return Err(Error::new("recovery needs an answer"));
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "r" | "rollback" => return Ok(Recovery::Rollback),
            "f" | "finish" => return Ok(Recovery::Finish),
            "q" | "quit" => return Err(Error::new("recovery declined, nothing was changed")),
            _ => {}
        }
    }
}

/// `apply 20261128-101500-000001 (65 items) was interrupted after 40 of 65 items`.
fn interrupted(entry: &Entry) -> String {
    let done = match entry.state {
        EntryState::Interrupted { done } => done,
        _ => entry.items,
    };
    format!(
        "{} was interrupted after {done} of {} items",
        describe(entry),
        entry.items
    )
}

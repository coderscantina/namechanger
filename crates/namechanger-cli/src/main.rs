//! The `namechanger` command: applies a preset to paths, shows what it would do by default, and
//! shares presets, history and undo with the app through the data dir.

mod batch;
mod cli;
mod error;
mod history;
mod out;
mod presets;
mod reasons;
mod recover;
mod rename;
mod scan_dates;
mod store;

use std::process::ExitCode;

use clap::Parser;

use cli::{Cli, Command};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Rename(args) => rename::run(args),
        Command::Presets(command) => presets::run(command),
        Command::History => history::list(),
        Command::Undo(args) => history::undo(args),
        Command::Redo(args) => history::redo(args),
        Command::ScanDates(args) => scan_dates::run(args),
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("namechanger: {error}");
            ExitCode::from(1)
        }
    }
}

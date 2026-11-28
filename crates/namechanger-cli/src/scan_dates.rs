//! `namechanger scan-dates`: the Reformat Date scan over the stems of a batch.

use std::process::ExitCode;

use namechanger_core::{Extensions, scan};
use namechanger_fs::SortBy;

use crate::batch::import_sorted;
use crate::cli::ScanArgs;
use crate::error::Result;

pub fn run(args: ScanArgs) -> Result<ExitCode> {
    let items = import_sorted(&args.paths, &args.import, SortBy::Name)?;
    let extensions = Extensions::default();
    let names: Vec<String> = items
        .iter()
        .filter_map(|item| {
            let name = item.path.file_name()?.to_string_lossy();
            Some(extensions.split(&name, item.kind).0.to_owned())
        })
        .collect();
    let result = scan(names.iter().map(String::as_str));
    if result.found.is_empty() && result.ambiguous.is_empty() {
        println!("No dates found in {} names.", names.len());
        return Ok(ExitCode::SUCCESS);
    }
    for found in &result.found {
        println!("{:<14} {}", found.format, count(found.files));
    }
    for ambiguous in &result.ambiguous {
        println!(
            "ambiguous: {} or {}, {} read both ways, pick one in the preset",
            ambiguous.day_first,
            ambiguous.month_first,
            count(ambiguous.files)
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn count(files: usize) -> String {
    match files {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    }
}

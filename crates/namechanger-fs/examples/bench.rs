//! Milestone 05 timings. Run in release:
//!
//! ```sh
//! cargo run --release -p namechanger-fs --example bench -- 10000
//! ```
//!
//! Creates N files in a temp dir on the local volume and times, for a plain rename (one step
//! per file) and a case-only rename (two steps per file through a temp name): the apply with
//! its journal, and the undo of it.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::{files, plan};
use namechanger_fs::{ApplyOptions, Journal};

const SUFFIX: &str = "schema = 1\n\n[[part]]\nkind = \"original\"\n\n  [[part.change]]\n  kind = \"insert\"\n  text = \"-done\"\n  at = \"end\"\n";
const UPPER: &str = "schema = 1\n\n[[part]]\nkind = \"original\"\n\n  [[part.change]]\n  kind = \"transform\"\n  case = \"upper\"\n";

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(10_000);
    for (label, preset) in [("plain", SUFFIX), ("case-only", UPPER)] {
        let root = tempfile::tempdir().expect("tempdir");
        let data = tempfile::tempdir().expect("tempdir");
        let names: Vec<String> = (0..count).map(|n| format!("file-{n:06}.txt")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let paths = files(root.path(), &names);
        let journal = Journal::open(data.path()).expect("journal");
        let batch = plan(&journal, &paths, preset);

        let started = Instant::now();
        let report = batch
            .apply(&journal, &ApplyOptions::default())
            .expect("apply");
        let apply = started.elapsed();
        let started = Instant::now();
        journal.undo(None, &ApplyOptions::default()).expect("undo");
        let undo = started.elapsed();
        println!(
            "{label:>9}: {} files, {} steps, apply {} ms, undo {} ms",
            report.items,
            report.steps,
            apply.as_millis(),
            undo.as_millis()
        );
    }
}

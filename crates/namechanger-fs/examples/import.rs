//! Times a recursive import: `cargo run --release -p namechanger-fs --example import -- [folder] [runs]`.
//! The folder defaults to the capacity set from `cargo xtask fixtures capacity`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use namechanger_fs::{ImportOptions, SortBy, import, sort};
use namechanger_meta::CancelToken;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().map(PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var_os("HOME").expect("HOME is set");
        PathBuf::from(home).join(".cache/namechanger-fixtures/capacity")
    });
    let runs: usize = args
        .next()
        .map_or(5, |n| n.parse().expect("runs is a number"));
    let options = ImportOptions {
        subfolders: true,
        ..ImportOptions::default()
    };
    println!("run  first batch  total     items   batches  sort by name");
    for run in 1..=runs {
        let start = Instant::now();
        let mut first = None;
        let mut items = Vec::new();
        let mut batches = 0;
        let report = import(
            std::slice::from_ref(&folder),
            options,
            &mut HashSet::new(),
            &CancelToken::new(),
            |batch| {
                first.get_or_insert_with(|| start.elapsed());
                batches += 1;
                items.extend(batch);
            },
        )
        .expect("not cancelled");
        let total = start.elapsed();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let sorting = Instant::now();
        sort(&mut items, SortBy::Name, false);
        let sorted = sorting.elapsed();
        println!(
            "{run:<4} {:>8.1} ms  {:>6.1} ms  {:>7}  {batches:>7}  {:>8.1} ms",
            first.unwrap_or_default().as_secs_f64() * 1e3,
            total.as_secs_f64() * 1e3,
            items.len(),
            sorted.as_secs_f64() * 1e3,
        );
    }
}

//! A crash in the middle of a 10k apply, then recovery in a fresh `Journal`.

mod common;

use std::collections::HashSet;

use common::{checksum, files, plan, renamed, tree};
use namechanger_fs::{ApplyOptions, EntryState, Error, Journal, Recovery};

const FILES: usize = 10_000;
/// Odd, so one file sits under its temp name, and not a multiple of 256, so the last `done`
/// lines were never written.
const CRASH_AFTER: u64 = 12_345;
/// Every stem to upper case: each rename is case-only and hops through a temp name.
const UPPER: &str = "schema = 1\n\n[[part]]\nkind = \"original\"\n\n  [[part.change]]\n  kind = \"transform\"\n  case = \"upper\"\n";

fn crash_then(how: Recovery) {
    let root = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let names: Vec<String> = (0..FILES).map(|n| format!("f{n:05}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let paths = files(root.path(), &names);
    let before = tree(root.path());
    let expected = renamed(&before, |name| name.replacen('f', "F", 1));

    let (id, touched) = {
        let journal = Journal::open(data.path()).expect("journal");
        let batch = plan(&journal, &paths, UPPER);
        assert_eq!(batch.plan.len(), 2 * FILES);
        let options = ApplyOptions {
            crash_after: Some(CRASH_AFTER),
            ..ApplyOptions::default()
        };
        let error = batch.apply(&journal, &options).unwrap_err();
        assert!(matches!(error, Error::Crashed(CRASH_AFTER)), "{error}");
        let touched: HashSet<usize> = batch.plan[..CRASH_AFTER as usize]
            .iter()
            .map(|step| step.item)
            .collect();
        (batch.id, touched.len() as u64)
    };
    let crashed = tree(root.path());
    let temps = crashed
        .keys()
        .filter(|k| k.starts_with(".namechanger-"))
        .count();
    assert_eq!((crashed.len(), temps), (FILES, 1));

    let journal = Journal::open(data.path()).expect("journal");
    let pending = journal.pending_recovery().expect("pending");
    assert_eq!(pending.len(), 1);
    assert_eq!(
        (pending[0].id.as_str(), &pending[0].state),
        (id.as_str(), &EntryState::Interrupted { done: touched })
    );
    let started = std::time::Instant::now();
    let outcome = journal
        .recover(&id, how, &ApplyOptions::default())
        .expect("recover");
    let took = started.elapsed();
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);

    let after = tree(root.path());
    let want = match how {
        Recovery::Rollback => &before,
        Recovery::Finish => &expected,
    };
    assert_eq!(after.len(), FILES);
    assert!(&after == want, "the tree after {how:?} differs");
    assert!(journal.pending_recovery().expect("pending").is_empty());
    println!(
        "{how:?}: crashed after {CRASH_AFTER} of {} steps, {temps} temp name, recovery ran {} steps in {} ms; tree {} before, {} crashed, {} after",
        2 * FILES,
        outcome.done,
        took.as_millis(),
        &checksum(&before)[..16],
        &checksum(&crashed)[..16],
        &checksum(&after)[..16],
    );
}

#[test]
fn a_crash_in_a_10k_apply_rolls_back() {
    crash_then(Recovery::Rollback);
}

#[test]
fn a_crash_in_a_10k_apply_finishes() {
    crash_then(Recovery::Finish);
}

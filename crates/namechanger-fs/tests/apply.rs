//! Apply, undo and redo on real volumes.

mod common;

use std::path::Path;

#[cfg(target_os = "macos")]
use common::CaseSensitiveVolume;
use common::{by_stem, files, mapping, plan, renamed, tree};
use namechanger_core::Preset;
use namechanger_fs::{
    ApplyOptions, EntryKind, EntryState, Error, Journal, KEEP, Reason, volume_facts,
};

/// Applies `pairs` to `names` in `dir`, then undoes and redoes, checking the tree each time.
fn round_trip(
    journal: &Journal,
    dir: &Path,
    names: &[&str],
    paths: &[&str],
    pairs: &[(&str, &str)],
) {
    files(dir, names);
    let before = tree(dir);
    let expected = renamed(&before, by_stem(pairs));
    let paths: Vec<_> = paths.iter().map(|p| dir.join(p)).collect();
    let batch = plan(journal, &paths, &mapping(pairs));
    batch
        .apply(journal, &ApplyOptions::default())
        .expect("apply");
    assert_eq!(tree(dir), expected, "applied in {}", dir.display());
    journal.undo(None, &ApplyOptions::default()).expect("undo");
    assert_eq!(tree(dir), before, "undone in {}", dir.display());
    journal.redo(None, &ApplyOptions::default()).expect("redo");
    assert_eq!(tree(dir), expected, "redone in {}", dir.display());
}

fn scenarios(root: &Path) {
    let data = tempfile::tempdir().expect("tempdir");
    let journal = Journal::open(data.path()).expect("journal");
    let both = ["a.txt", "b.txt"];
    round_trip(
        &journal,
        &root.join("swap"),
        &both,
        &both,
        &[("a", "b"), ("b", "a")],
    );
    let three = ["x.txt", "y.txt", "z.txt"];
    let cycle = [("x", "y"), ("y", "z"), ("z", "x")];
    round_trip(&journal, &root.join("cycle"), &three, &three, &cycle);
    let photo = ["photo.jpg"];
    round_trip(
        &journal,
        &root.join("case"),
        &photo,
        &photo,
        &[("photo", "Photo")],
    );
    // The folder comes first in display order but must be renamed after its contents.
    round_trip(
        &journal,
        &root.join("nested"),
        &["d/", "d/x.txt"],
        &["d", "d/x.txt"],
        &[("d", "e"), ("x", "y")],
    );
    if volume_facts(root).expect("facts").case_sensitive {
        let both = ["a.txt", "A.txt"];
        round_trip(
            &journal,
            &root.join("case-swap"),
            &both,
            &both,
            &[("a", "A"), ("A", "a")],
        );
    }
}

#[test]
fn swaps_cycles_case_and_nested_renames_on_the_temp_volume() {
    let root = tempfile::tempdir().expect("tempdir");
    if cfg!(target_os = "macos") {
        let facts = volume_facts(root.path()).expect("facts");
        assert!(
            !facts.case_sensitive && facts.normalization_insensitive,
            "{facts:?}"
        );
    }
    scenarios(root.path());
}

/// Needs `hdiutil`. Run with `cargo test -p namechanger-fs --test apply -- --ignored`.
#[test]
#[ignore = "mounts a disk image with hdiutil"]
#[cfg(target_os = "macos")]
fn swaps_cycles_case_and_nested_renames_on_case_sensitive_apfs() {
    let volume = CaseSensitiveVolume::new();
    let facts = volume_facts(&volume.mount).expect("facts");
    assert!(
        facts.case_sensitive && facts.normalization_insensitive,
        "{facts:?}"
    );
    scenarios(&volume.mount);
}

#[test]
fn a_target_created_after_the_preview_is_never_overwritten() {
    let root = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let journal = Journal::open(data.path()).expect("journal");
    let paths = files(root.path(), &["a.txt", "c.txt", "e.txt"]);
    let batch = plan(
        &journal,
        &paths,
        &mapping(&[("a", "b"), ("c", "d"), ("e", "f")]),
    );
    std::fs::write(root.path().join("d.txt"), "late").expect("write");

    let error = batch.apply(&journal, &ApplyOptions::default()).unwrap_err();
    let Error::Stopped { id, done, failure } = error else {
        panic!("{error}");
    };
    assert_eq!((id.as_str(), done), (batch.id.as_str(), 1));
    assert!(matches!(failure.reason, Reason::TargetExists), "{failure}");
    assert_eq!(
        std::fs::read_to_string(root.path().join("d.txt")).expect("read"),
        "late"
    );
    assert!(root.path().join("c.txt").exists() && root.path().join("e.txt").exists());
    let history = journal.history().expect("history");
    assert_eq!(
        history[0].state,
        EntryState::Stopped {
            step: 2,
            error: failure.reason.to_string()
        }
    );

    // Rolling back the completed step puts `a` back.
    journal
        .undo(Some(&id), &ApplyOptions::default())
        .expect("undo");
    assert!(root.path().join("a.txt").exists() && !root.path().join("b.txt").exists());
}

#[test]
fn undo_after_reopening_restores_names_and_rules_and_redo_reapplies() {
    let root = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let paths = files(root.path(), &["one.txt", "two.txt"]);
    let original = tree(root.path());
    let first = mapping(&[("one", "uno")]);
    let second = mapping(&[("two", "dos")]);
    {
        let journal = Journal::open(data.path()).expect("journal");
        plan(&journal, &paths[..1], &first)
            .apply(&journal, &ApplyOptions::default())
            .expect("apply");
        plan(&journal, &paths[1..], &second)
            .apply(&journal, &ApplyOptions::default())
            .expect("apply");
    }
    let applied = tree(root.path());

    let journal = Journal::open(data.path()).expect("journal");
    let undone = journal.undo(None, &ApplyOptions::default()).expect("undo");
    assert_eq!(
        Preset::from_toml(&undone.preset),
        Preset::from_toml(&second)
    );
    assert!(undone.skipped.is_empty() && undone.done == 1);
    let undone = journal.undo(None, &ApplyOptions::default()).expect("undo");
    assert_eq!(undone.preset, first);
    assert_eq!(tree(root.path()), original);
    let undo_first = undone.id;
    assert!(matches!(
        journal.undo(None, &ApplyOptions::default()),
        Err(Error::NothingToUndo)
    ));

    let redone = journal
        .redo(Some(&undo_first), &ApplyOptions::default())
        .expect("redo");
    assert_eq!(redone.preset, first);
    assert!(matches!(
        journal.redo(Some(&undo_first), &ApplyOptions::default()),
        Err(Error::NotRedoable(id)) if id == undo_first
    ));
    let redone = journal.redo(None, &ApplyOptions::default()).expect("redo");
    assert_eq!(redone.preset, second);
    assert_eq!(tree(root.path()), applied);
    assert!(matches!(
        journal.redo(None, &ApplyOptions::default()),
        Err(Error::NothingToRedo)
    ));

    let kinds: Vec<_> = journal
        .history()
        .expect("history")
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert!(
        matches!(
            kinds.as_slice(),
            [
                EntryKind::Redo { .. },
                EntryKind::Redo { .. },
                EntryKind::Undo { .. },
                EntryKind::Undo { .. },
                EntryKind::Apply,
                EntryKind::Apply
            ]
        ),
        "{kinds:?}"
    );
}

#[test]
fn undo_skips_and_reports_files_changed_since() {
    let root = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let journal = Journal::open(data.path()).expect("journal");
    let paths = files(root.path(), &["a.txt", "b.txt"]);
    plan(&journal, &paths, &mapping(&[("a", "x"), ("b", "y")]))
        .apply(&journal, &ApplyOptions::default())
        .expect("apply");
    // `x` is replaced by another file under the same name. The new file is written before the
    // old one goes, so ext4 can't hand it the freed inode (undo knows files by dev and inode).
    std::fs::write(root.path().join("other.tmp"), "other").expect("write");
    std::fs::rename(root.path().join("other.tmp"), root.path().join("x.txt")).expect("replace");

    let outcome = journal.undo(None, &ApplyOptions::default()).expect("undo");
    assert_eq!(outcome.done, 1);
    assert_eq!(outcome.skipped.len(), 1);
    assert!(matches!(outcome.skipped[0].reason, Reason::Changed));
    assert!(root.path().join("b.txt").exists() && root.path().join("x.txt").exists());
}

#[test]
fn the_history_keeps_the_newest_entries() {
    let root = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let journal = Journal::open(data.path()).expect("journal");
    let mut path = files(root.path(), &["n0.txt"]).remove(0);
    let mut ids = Vec::new();
    for n in 0..KEEP + 3 {
        let batch = plan(
            &journal,
            std::slice::from_ref(&path),
            &mapping(&[(&format!("n{n}"), &format!("n{}", n + 1))]),
        );
        batch
            .apply(&journal, &ApplyOptions::default())
            .expect("apply");
        ids.push(batch.id);
        path = root.path().join(format!("n{}.txt", n + 1));
    }
    let history: Vec<String> = journal
        .history()
        .expect("history")
        .into_iter()
        .map(|e| e.id)
        .collect();
    ids.reverse();
    ids.truncate(KEEP);
    assert_eq!(history, ids);
}

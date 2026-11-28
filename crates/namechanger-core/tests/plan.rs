//! Conflicts against folder facts, Make unique, and plan ordering.

mod common;

use std::path::{Path, PathBuf};

use common::{context, item, item_of, rules};
use namechanger_core::{
    Composer, Conflict, Folder, Folders, Item, ItemKind, NoMetadata, PlanError, RowResult,
    RuleList, Status, VolumeFacts, build_plan,
};

const APFS: VolumeFacts = VolumeFacts {
    case_sensitive: false,
    normalization_insensitive: true,
};
const EXT4: VolumeFacts = VolumeFacts {
    case_sensitive: true,
    normalization_insensitive: false,
};

/// Renames stems by Regex changes: `pairs` are (from, to). Each target gets a `#` in front so
/// a later change does not match it again, and a last change drops the `#`.
fn mapping(pairs: &[(&str, &str)]) -> RuleList {
    let mut toml = String::from("[[part]]\nkind = \"original\"\n");
    let change = |pattern: &str, replace: &str| {
        format!(
            "\n[[part.change]]\nkind = \"regex\"\npattern = '{pattern}'\nreplace = \"{replace}\"\n"
        )
    };
    for (from, to) in pairs {
        toml.push_str(&change(&format!("^{from}$"), &format!("#{to}")));
    }
    toml.push_str(&change("^#", ""));
    rules(&toml)
}

/// One folder with the given facts holding exactly the items in it, plus `others`.
fn folders(items: &[Item], facts: VolumeFacts, others: &[&str]) -> Folders {
    let mut folders = Folders::new();
    let mut by_parent: std::collections::HashMap<PathBuf, Vec<String>> = Default::default();
    for item in items {
        let parent = item.path.parent().expect("parent").to_path_buf();
        let name = item
            .path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        by_parent.entry(parent).or_default().push(name);
    }
    for (parent, mut names) in by_parent {
        names.extend(others.iter().map(|s| s.to_string()));
        folders.insert(parent, Folder::new(facts, names));
    }
    folders
}

fn preview(list: &RuleList, items: &[Item], folders: &Folders) -> Vec<RowResult> {
    Composer::new(list).preview(items, &NoMetadata, folders, &context())
}

fn plan(list: &RuleList, items: &[Item], facts: VolumeFacts) -> Vec<(String, String)> {
    let folders = folders(items, facts, &[]);
    let rows = preview(list, items, &folders);
    let steps = build_plan(items, &rows, &folders, "J").expect("no conflicts");
    let short = |path: &Path| path.to_string_lossy().trim_start_matches("/r/").to_owned();
    steps
        .iter()
        .map(|step| {
            assert_eq!(
                step.from.parent(),
                step.to.parent(),
                "a step stays in its folder"
            );
            assert_eq!(items[step.item].path.parent(), step.from.parent());
            (short(&step.from), short(&step.to))
        })
        .collect()
}

fn pairs(steps: &[(&str, &str)]) -> Vec<(String, String)> {
    steps
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn a_swap_is_not_a_conflict_and_goes_through_a_temp_name() {
    let items = [item("/r/a.txt"), item("/r/b.txt")];
    let list = mapping(&[("a", "b"), ("b", "a")]);
    let rows = preview(&list, &items, &folders(&items, APFS, &[]));
    assert!(rows.iter().all(|row| row.status() == Status::Renamed));
    assert_eq!(
        plan(&list, &items, APFS),
        pairs(&[
            ("a.txt", ".namechanger-J-1"),
            ("b.txt", "a.txt"),
            (".namechanger-J-1", "b.txt"),
        ])
    );
}

#[test]
fn a_three_file_cycle_breaks_at_its_first_member() {
    let items = [item("/r/1.txt"), item("/r/2.txt"), item("/r/3.txt")];
    let list = mapping(&[("1", "2"), ("2", "3"), ("3", "1")]);
    assert_eq!(
        plan(&list, &items, EXT4),
        pairs(&[
            ("1.txt", ".namechanger-J-1"),
            ("3.txt", "1.txt"),
            ("2.txt", "3.txt"),
            (".namechanger-J-1", "2.txt"),
        ])
    );
}

#[test]
fn a_chain_runs_from_its_free_end() {
    let items = [item("/r/1.txt"), item("/r/2.txt"), item("/r/3.txt")];
    let list = mapping(&[("1", "2"), ("2", "3"), ("3", "4")]);
    assert_eq!(
        plan(&list, &items, APFS),
        pairs(&[("3.txt", "4.txt"), ("2.txt", "3.txt"), ("1.txt", "2.txt")])
    );
}

#[test]
fn case_only_and_normalization_only_renames_hop_through_a_temp_name() {
    let items = [item("/r/Photo.JPG"), item("/r/Cafe\u{301}.txt")];
    let list = rules(
        "[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"regex\"\npattern = 'e\\x{301}'\nreplace = \"\u{e9}\"\n\n[[part]]\nkind = \"extension\"\nmode = \"keep\"\n\n[[part.change]]\nkind = \"transform\"\ncase = \"lower\"\n",
    );
    for facts in [APFS, EXT4] {
        let rows = preview(&list, &items, &folders(&items, facts, &[]));
        assert_eq!(rows[0].name(), "Photo.jpg");
        assert_eq!(rows[1].name(), "Caf\u{e9}.txt");
        assert!(
            rows.iter().all(|row| row.status() == Status::Renamed),
            "{facts:?}"
        );
        assert_eq!(
            plan(&list, &items, facts),
            pairs(&[
                ("Photo.JPG", ".namechanger-J-1"),
                (".namechanger-J-1", "Photo.jpg"),
                ("Cafe\u{301}.txt", ".namechanger-J-2"),
                (".namechanger-J-2", "Caf\u{e9}.txt"),
            ])
        );
    }
}

#[test]
fn a_case_swap_on_a_case_sensitive_volume_still_orders_its_hops() {
    let items = [item("/r/a.txt"), item("/r/A.txt")];
    let list = mapping(&[("a", "A"), ("A", "a")]);
    assert_eq!(
        plan(&list, &items, EXT4),
        pairs(&[
            ("a.txt", ".namechanger-J-1"),
            ("A.txt", ".namechanger-J-2"),
            (".namechanger-J-2", "a.txt"),
            (".namechanger-J-1", "A.txt"),
        ])
    );
}

#[test]
fn nested_folders_rename_deepest_first() {
    let items = [
        item_of("/r/top", ItemKind::Folder),
        item_of("/r/top/mid", ItemKind::Folder),
        item("/r/top/mid/deep.txt"),
        item("/r/top/file.txt"),
    ];
    let list = rules("[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"text\"\ntext = \"_x\"\n");
    assert_eq!(
        plan(&list, &items, APFS),
        pairs(&[
            ("top/mid/deep.txt", "top/mid/deep_x.txt"),
            ("top/mid", "top/mid_x"),
            ("top/file.txt", "top/file_x.txt"),
            ("top", "top_x"),
        ])
    );
}

#[test]
fn collisions_follow_the_volume_comparison() {
    let items = [
        item("/r/report 1.txt"),
        item("/r/report_1.txt"),
        item("/r/REPORT-1.txt"),
    ];
    let list = rules(
        "[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"regex\"\npattern = '[_-]'\nreplace = \" \"\n",
    );
    let rows = preview(&list, &items, &folders(&items, APFS, &[]));
    assert_eq!(rows[0].status(), Status::Unchanged);
    assert_eq!(rows[1].conflicts(), [Conflict::Exists, Conflict::Duplicate]);
    assert_eq!(rows[2].conflicts(), [Conflict::Exists, Conflict::Duplicate]);

    let rows = preview(&list, &items, &folders(&items, EXT4, &[]));
    assert_eq!(rows[1].conflicts(), [Conflict::Exists]);
    assert_eq!(
        rows[2].status(),
        Status::Renamed,
        "REPORT 1 differs in case"
    );

    // Two renamed rows meeting on one new name.
    let items = [item("/r/a_1.txt"), item("/r/A-1.txt")];
    let rows = preview(&list, &items, &folders(&items, APFS, &[]));
    assert!(
        rows.iter()
            .all(|row| row.conflicts() == [Conflict::Duplicate])
    );
    let rows = preview(&list, &items, &folders(&items, EXT4, &[]));
    assert!(rows.iter().all(|row| row.status() == Status::Renamed));

    // NFC and NFD spellings are one name only where the volume says so.
    let items = [item("/r/Caf\u{e9}x.txt")];
    let drop_x = rules(
        "[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"truncate\"\nkeep = \"first\"\nlength = 4\n",
    );
    let rows = preview(
        &drop_x,
        &items,
        &folders(&items, APFS, &["Cafe\u{301}.txt"]),
    );
    assert_eq!(rows[0].conflicts(), [Conflict::Exists]);
    let rows = preview(
        &drop_x,
        &items,
        &folders(&items, EXT4, &["Cafe\u{301}.txt"]),
    );
    assert_eq!(rows[0].status(), Status::Renamed);
}

#[test]
fn entries_outside_the_batch_block_and_unknown_folders_compare_strictly() {
    let items = [item("/r/a.txt")];
    let list = mapping(&[("a", "b")]);
    let rows = preview(&list, &items, &folders(&items, EXT4, &["b.txt"]));
    assert_eq!(rows[0].conflicts(), [Conflict::Exists]);
    let rows = preview(&list, &items, &folders(&items, EXT4, &["B.txt"]));
    assert_eq!(rows[0].status(), Status::Renamed);
    // No facts for the folder: compared case-insensitively, but no entries known.
    let rows = preview(
        &mapping(&[("a", "b"), ("c", "B")]),
        &[item("/r/a.txt"), item("/r/c.txt")],
        &Folders::new(),
    );
    assert!(
        rows.iter()
            .all(|row| row.conflicts() == [Conflict::Duplicate])
    );
}

#[test]
fn make_unique_counts_past_taken_names_in_display_order() {
    let items = [
        item("/r/report_1.txt"),
        item("/r/report-1.txt"),
        item("/r/x.txt"),
        item("/r/y.txt"),
    ];
    let mut list = mapping(&[("report[_-]1", "report"), ("x", "report"), ("y", "solo")]);
    list.add_make_unique();
    list.add_make_unique();
    assert_eq!(list.whole.len(), 1);
    let folders = folders(&items, APFS, &["report.txt", "Report 3.txt"]);
    let rows = preview(&list, &items, &folders);
    let names: Vec<_> = rows.iter().map(RowResult::name).collect();
    assert_eq!(
        names,
        ["report 2.txt", "report 4.txt", "report 5.txt", "solo.txt"]
    );
    assert!(rows.iter().all(|row| row.status() == Status::Renamed));
    assert_eq!(rows[0].stem(), "report 2");
    assert!(build_plan(&items, &rows, &folders, "J").is_ok());
}

#[test]
fn a_plan_is_refused_while_conflicts_remain() {
    let items = [item("/r/a.txt"), item("/r/b.txt")];
    let list = mapping(&[("a", "c"), ("b", "c")]);
    let folders = folders(&items, APFS, &[]);
    let rows = preview(&list, &items, &folders);
    assert_eq!(
        build_plan(&items, &rows, &folders, "J"),
        Err(PlanError::Conflicts(2))
    );
    // Rows that skipped the conflict check are refused too.
    let rows = Composer::new(&list).compose(&items, &NoMetadata, &context());
    assert!(build_plan(&items, &rows, &folders, "J").is_err());
}

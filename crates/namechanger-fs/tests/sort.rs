//! Sorting imported items, and the Serializer following a manual order.

use std::collections::HashSet;
use std::path::PathBuf;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::rules::{SerializerPart, SerializerScope};
use namechanger_core::{Composer, Context, Item, NoMetadata, Part, PartKind, RuleList};
use namechanger_fs::{ImportOptions, SortBy, import, move_items, sort};
use namechanger_meta::CancelToken;

fn files(names: &[&str]) -> (tempfile::TempDir, Vec<Item>) {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        std::fs::write(dir.path().join(name), name.repeat(2)).unwrap();
    }
    let mut items = Vec::new();
    import(
        &[PathBuf::from(dir.path())],
        ImportOptions::default(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    (dir, items)
}

fn names(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|item| {
            item.path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn name_order_is_natural() {
    let (_dir, mut items) = files(&["file10.txt", "file2.txt", "File1.txt", "file02b.txt"]);
    sort(&mut items, SortBy::Name, false);
    assert_eq!(
        names(&items),
        ["File1.txt", "file2.txt", "file02b.txt", "file10.txt"]
    );
    sort(&mut items, SortBy::Name, true);
    assert_eq!(
        names(&items),
        ["file10.txt", "file02b.txt", "file2.txt", "File1.txt"]
    );
}

#[test]
fn size_and_kind_orders_break_ties_by_name() {
    let (_dir, mut items) = files(&["bb.txt", "a.md", "c.txt", "ddd.md"]);
    sort(&mut items, SortBy::Size, false);
    // Contents are the name twice, so size follows name length.
    assert_eq!(names(&items), ["a.md", "c.txt", "bb.txt", "ddd.md"]);
    sort(&mut items, SortBy::Kind, false);
    assert_eq!(names(&items), ["a.md", "ddd.md", "bb.txt", "c.txt"]);
}

#[test]
fn the_serializer_follows_a_manual_order() {
    let (_dir, mut items) = files(&["a.txt", "b.txt", "c.txt", "d.txt"]);
    sort(&mut items, SortBy::Name, false);
    // Drag c and d in front of b.
    move_items(&mut items, &[3, 2], 1);
    sort(&mut items, SortBy::Manual, false);
    assert_eq!(names(&items), ["a.txt", "c.txt", "d.txt", "b.txt"]);

    let rules = RuleList {
        parts: vec![
            Part::new(PartKind::Original),
            Part::new(PartKind::Serializer(SerializerPart {
                start: 1,
                step: 1,
                padding: 0,
                scope: SerializerScope::List,
            })),
            Part::new(PartKind::Extension(
                namechanger_core::rules::ExtensionPart::keep(),
            )),
        ],
        whole: Vec::new(),
    };
    let context = Context::new(Timestamp::UNIX_EPOCH, TimeZone::UTC);
    let rows = Composer::new(&rules).compose(&items, &NoMetadata, &context);
    let new: Vec<&str> = rows.iter().map(|row| row.name()).collect();
    assert_eq!(new, ["a1.txt", "c2.txt", "d3.txt", "b4.txt"]);
}

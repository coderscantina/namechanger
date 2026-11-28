//! One test per filter condition on the generated correctness set, and their AND.

use std::collections::HashSet;
use std::path::PathBuf;

use namechanger_core::Item;
use namechanger_fs::{
    Condition, Filtered, ImportOptions, Kind, SortBy, filter, filter_fields, import, sort,
};
use namechanger_meta::{CancelToken, Meta};
use regex::Regex;
use xtask::fixtures::{Set, generate};

fn fixtures() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = generate(Set::Correctness, dir.path()).unwrap().root;
    (dir, root)
}

/// `media/` and the top of `nested/` with its folders, sorted by folder and name.
fn media(root: &std::path::Path) -> Vec<Item> {
    let mut items = Vec::new();
    import(
        &[root.join("media"), root.join("nested")],
        ImportOptions {
            include_folders: true,
            ..ImportOptions::default()
        },
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    sort(&mut items, SortBy::Name, false);
    items
}

/// Names of the kept items, checking that kept and excluded split the list.
fn kept(items: &[Item], conditions: &[Condition]) -> Vec<String> {
    let meta = Meta::new();
    let fields = filter_fields(conditions);
    meta.load(items, &fields, &CancelToken::new(), &|_| {})
        .unwrap();
    let Filtered { kept, excluded } = filter(items, conditions, &meta);
    let mut all: Vec<usize> = kept.iter().chain(&excluded).copied().collect();
    all.sort();
    assert_eq!(all, (0..items.len()).collect::<Vec<_>>());
    kept.iter()
        .map(|&i| {
            items[i]
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn kind_keeps_the_chosen_kinds() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    assert_eq!(
        kept(&items, &[Condition::Kind(vec![Kind::Image])]),
        ["IMG_4821.JPG", "no exif.jpg"]
    );
    assert_eq!(
        kept(&items, &[Condition::Kind(vec![Kind::Audio])]),
        ["01 Intro.mp3", "track07 Song Name.flac"]
    );
    assert_eq!(
        kept(&items, &[Condition::Kind(vec![Kind::Document])]),
        [
            "[Draft] Notes (v2).txt",
            "Holiday Report 09.01.2024.pdf",
            "top.txt"
        ]
    );
    assert_eq!(
        kept(&items, &[Condition::Kind(vec![Kind::Folder])]),
        ["empty folder", "Folder With Spaces", "level1"]
    );
}

#[test]
fn name_contains_ignores_case_and_normalization() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    assert_eq!(
        kept(&items, &[Condition::NameContains("img_".to_owned())]),
        ["IMG_4821.JPG"]
    );
    let unicode = root.join("unicode");
    let mut items = Vec::new();
    import(
        &[unicode.join("nfc"), unicode.join("nfd")],
        ImportOptions::default(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    // One spelling typed, both spellings on disk found.
    assert_eq!(
        kept(&items, &[Condition::NameContains("CAFÉ".to_owned())]).len(),
        2
    );
}

#[test]
fn size_keeps_the_range() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    let small = kept(
        &items,
        &[Condition::Size {
            min: None,
            max: Some(16),
        }],
    );
    // Folders count as zero, the text files hold a few bytes.
    assert_eq!(
        small,
        [
            "[Draft] Notes (v2).txt",
            "Show.Name.S01E02.1080p.mkv",
            "empty folder",
            "Folder With Spaces",
            "level1",
            "top.txt"
        ]
    );
    // The JPEG is 486 bytes, the PDF 761 and the MP3 about 3.5 KB.
    assert_eq!(
        kept(
            &items,
            &[Condition::Size {
                min: Some(486),
                max: Some(761)
            }]
        ),
        ["Holiday Report 09.01.2024.pdf", "IMG_4821.JPG"]
    );
}

#[test]
fn regex_matches_the_name() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    let pattern = Regex::new(r"(?i)\.jpe?g$").unwrap();
    assert_eq!(
        kept(&items, &[Condition::Regex(pattern)]),
        ["IMG_4821.JPG", "no exif.jpg"]
    );
}

#[test]
fn exif_date_keeps_the_range_and_drops_files_without_one() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    // Taken 2024-09-01 14:03 +02:00.
    let taken = |from: &str, until: &str| Condition::Taken {
        from: Some(from.parse().unwrap()),
        until: Some(until.parse().unwrap()),
    };
    assert_eq!(
        kept(&items, &[taken("2024-09-01T00:00Z", "2024-09-02T00:00Z")]),
        ["IMG_4821.JPG"]
    );
    assert!(kept(&items, &[taken("2024-09-01T12:04Z", "2024-09-02T00:00Z")]).is_empty());
    let open = Condition::Taken {
        from: None,
        until: None,
    };
    assert_eq!(kept(&items, &[open]), ["IMG_4821.JPG"]);
}

#[test]
fn conditions_compose_with_and() {
    let (_dir, root) = fixtures();
    let items = media(&root);
    let conditions = [
        Condition::Kind(vec![Kind::Image, Kind::Document]),
        Condition::NameContains("o".to_owned()),
    ];
    assert_eq!(
        kept(&items, &conditions),
        [
            "[Draft] Notes (v2).txt",
            "Holiday Report 09.01.2024.pdf",
            "no exif.jpg",
            "top.txt"
        ]
    );
    assert_eq!(kept(&items, &[]).len(), items.len());
}

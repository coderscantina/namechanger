//! Import on the generated correctness set: packages, hidden files, links, nested folders,
//! duplicates and import roots.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use namechanger_core::{Item, ItemKind};
use namechanger_fs::{ImportOptions, import};
use namechanger_meta::CancelToken;
use xtask::fixtures::{Set, generate};

fn fixtures() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = generate(Set::Correctness, dir.path()).unwrap().root;
    (dir, root)
}

fn run(paths: &[&Path], options: ImportOptions) -> Vec<Item> {
    let mut items = Vec::new();
    let report = import(
        paths,
        options,
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.added, items.len());
    items
}

/// Paths relative to `base`, folders with a trailing slash, sorted.
fn names(items: &[Item], base: &Path) -> Vec<String> {
    let mut names: Vec<String> = items
        .iter()
        .map(|item| {
            let name = item.path.strip_prefix(base).unwrap().display().to_string();
            match item.kind {
                ItemKind::Folder => format!("{name}/"),
                _ => name,
            }
        })
        .collect();
    names.sort();
    names
}

fn kind(items: &[Item], name: &str) -> ItemKind {
    items
        .iter()
        .find(|item| item.path.file_name().unwrap() == name)
        .unwrap()
        .kind
}

#[test]
fn packages_are_one_item() {
    let (_dir, root) = fixtures();
    let folder = root.join("packages");
    let options = ImportOptions {
        subfolders: true,
        include_folders: true,
        ..ImportOptions::default()
    };
    let items = run(&[&folder], options);
    assert_eq!(
        names(&items, &folder),
        [
            "Example.app",
            "Holiday.photoslibrary",
            "plain folder.app.backup/",
            "plain folder.app.backup/inside.txt",
        ]
    );
    assert_eq!(kind(&items, "Example.app"), ItemKind::Package);
    assert_eq!(kind(&items, "Holiday.photoslibrary"), ItemKind::Package);
    assert!(
        items
            .iter()
            .all(|item| item.size == 0 || item.kind == ItemKind::File)
    );

    // A package passed in directly is one item too, never expanded.
    let app = folder.join("Example.app");
    let items = run(&[&app], options);
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].kind, &*items[0].root), (ItemKind::Package, &*app));
}

#[test]
fn hidden_entries_are_skipped_unless_enabled() {
    let (_dir, root) = fixtures();
    let folder = root.join("hidden");
    let recursive = ImportOptions {
        subfolders: true,
        ..ImportOptions::default()
    };
    assert_eq!(names(&run(&[&folder], recursive), &folder), ["visible.txt"]);

    let with_hidden = ImportOptions {
        hidden: true,
        ..recursive
    };
    assert_eq!(
        names(&run(&[&folder], with_hidden), &folder),
        [
            ".config/settings.toml",
            ".hidden.txt",
            ".zshrc",
            "visible.txt"
        ]
    );

    // A hidden path passed in directly is what the user asked for.
    let zshrc = folder.join(".zshrc");
    assert_eq!(run(&[&zshrc], recursive).len(), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn the_macos_hidden_flag_hides_an_entry() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flagged.txt"), "x").unwrap();
    std::fs::write(dir.path().join("shown.txt"), "x").unwrap();
    let status = std::process::Command::new("chflags")
        .arg("hidden")
        .arg(dir.path().join("flagged.txt"))
        .status()
        .unwrap();
    assert!(status.success());
    let base = dir.path().canonicalize().unwrap();
    let items = run(&[&base], ImportOptions::default());
    assert_eq!(names(&items, &base), ["shown.txt"]);
}

#[test]
fn links_are_items_and_never_followed() {
    let (_dir, root) = fixtures();
    let folder = root.join("links");
    let options = ImportOptions {
        subfolders: true,
        include_folders: true,
        ..ImportOptions::default()
    };
    let items = run(&[&folder], options);
    assert_eq!(names(&items, &folder), ["dangling", "to file", "to folder"]);
    assert!(items.iter().all(|item| item.kind == ItemKind::Symlink));
    assert!(items.iter().all(|item| item.size == 0));

    // A link to a folder passed in directly is not expanded.
    let items = run(&[&folder.join("to folder")], options);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, ItemKind::Symlink);
}

#[test]
fn nested_folders_expand_one_level_or_all() {
    let (_dir, root) = fixtures();
    let folder = root.join("nested");

    let top = run(&[&folder], ImportOptions::default());
    assert_eq!(names(&top, &folder), ["top.txt"]);

    let with_folders = ImportOptions {
        include_folders: true,
        ..ImportOptions::default()
    };
    assert_eq!(
        names(&run(&[&folder], with_folders), &folder),
        ["Folder With Spaces/", "empty folder/", "level1/", "top.txt"]
    );

    let all = ImportOptions {
        subfolders: true,
        ..ImportOptions::default()
    };
    let items = run(&[&folder], all);
    assert_eq!(
        names(&items, &folder),
        [
            "Folder With Spaces/inner.txt",
            "level1/a.txt",
            "level1/level2/b.txt",
            "level1/level2/level3/deep.txt",
            "top.txt",
        ]
    );
    assert!(items.iter().all(|item| *item.root == *folder));

    // Not expanded, the folder itself is the item.
    let itself = ImportOptions {
        expand_folders: false,
        ..ImportOptions::default()
    };
    let items = run(&[&folder], itself);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, ItemKind::Folder);
}

#[test]
fn a_path_is_added_once() {
    let (_dir, root) = fixtures();
    let folder = root.join("cycle");
    let file = folder.join("1.txt");
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let paths = [folder.clone(), file.clone(), folder.join(".").join("1.txt")];
    let report = import(
        &paths,
        ImportOptions::default(),
        &mut seen,
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    assert_eq!((report.added, report.duplicates), (3, 1));
    assert_eq!(names(&items, &folder), ["1.txt", "2.txt", "3.txt"]);

    // A later import skips what the list already has.
    let report = import(
        &[file],
        ImportOptions::default(),
        &mut seen,
        &CancelToken::new(),
        |_| panic!("nothing new"),
    )
    .unwrap();
    assert_eq!((report.added, report.duplicates), (0, 1));
}

#[test]
fn every_item_remembers_its_root_and_unreadable_paths_are_reported() {
    let (_dir, root) = fixtures();
    let swap = root.join("swap");
    let single = root.join("case/Photo.JPG");
    let missing = root.join("missing");
    let mut items = Vec::new();
    let report = import(
        &[swap.clone(), single.clone(), missing.clone()],
        ImportOptions::default(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    assert_eq!(items.len(), 3);
    for item in &items {
        let expected = if item.path == single { &single } else { &swap };
        assert_eq!(&*item.root, expected.as_path());
    }
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].path, missing);
}

//! Real files in temp dirs: items from disk, plans from core, and tree checksums.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::{
    Composer, Context, FileId, Folders, Item, ItemKind, NoMetadata, PlanStep, Preset, build_plan,
};
use namechanger_fs::{ApplyOptions, ApplyReport, Error, Journal, folder};
use sha2::{Digest, Sha256};

/// An item as import would build it, from `lstat`.
pub fn item(path: &Path) -> Item {
    let meta = std::fs::symlink_metadata(path).expect("lstat");
    let kind = if meta.file_type().is_symlink() {
        ItemKind::Symlink
    } else if meta.is_dir() {
        ItemKind::Folder
    } else {
        ItemKind::File
    };
    Item {
        path: path.to_owned(),
        id: FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        },
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: Timestamp::new(meta.mtime(), meta.mtime_nsec() as i32).expect("mtime"),
        root: Arc::from(path.parent().expect("parent")),
        kind,
    }
}

/// Files named and filled with `names` under `dir`; a trailing `/` makes a folder.
pub fn files(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| {
            let path = dir.join(name.trim_end_matches('/'));
            if name.ends_with('/') {
                std::fs::create_dir_all(&path).expect("mkdir");
            } else {
                std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
                std::fs::write(&path, name).expect("write");
            }
            path
        })
        .collect()
}

/// A preset renaming stems by Regex changes: `pairs` are (from, to). Each target gets a `#`
/// in front so a later change does not match it again, and a last change drops the `#`.
pub fn mapping(pairs: &[(&str, &str)]) -> String {
    let mut toml = String::from("schema = 1\n\n[[part]]\nkind = \"original\"\n");
    let change = |pattern: &str, replace: &str| {
        format!(
            "\n[[part.change]]\nkind = \"regex\"\npattern = '{pattern}'\nreplace = \"{replace}\"\n"
        )
    };
    for (from, to) in pairs {
        toml.push_str(&change(&format!("^{from}$"), &format!("#{to}")));
    }
    toml.push_str(&change("^#", ""));
    toml
}

/// The batch, its plan and the preset it was made with, against the folders on disk.
pub struct Batch {
    pub items: Vec<Item>,
    pub plan: Vec<PlanStep>,
    pub preset: String,
    pub id: String,
}

pub fn plan(journal: &Journal, paths: &[PathBuf], preset: &str) -> Batch {
    let rules = Preset::from_toml(preset).expect("preset").rules;
    let items: Vec<Item> = paths.iter().map(|path| item(path)).collect();
    let mut folders = Folders::new();
    for item in &items {
        let parent = item.path.parent().expect("parent");
        if !folders.contains_key(parent) {
            folders.insert(parent.to_owned(), folder(parent).expect("folder"));
        }
    }
    let context = Context::new(Timestamp::now(), TimeZone::UTC);
    let rows = Composer::new(&rules).preview(&items, &NoMetadata, &folders, &context);
    let id = journal.new_id();
    let plan = build_plan(&items, &rows, &folders, &id).expect("no conflicts");
    Batch {
        items,
        plan,
        preset: preset.to_owned(),
        id,
    }
}

impl Batch {
    pub fn apply(&self, journal: &Journal, options: &ApplyOptions) -> Result<ApplyReport, Error> {
        journal.apply(&self.id, &self.items, &self.plan, &self.preset, options)
    }
}

/// Every entry below `root` with the SHA-256 of its contents (`dir` for folders).
pub fn tree(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        let rel = path.strip_prefix(root).expect("below root");
        let rel = rel.to_string_lossy().into_owned();
        if path.is_dir() {
            out.insert(rel, "dir".into());
            walk(root, &path, out);
        } else {
            let digest = Sha256::digest(std::fs::read(&path).expect("read"));
            out.insert(rel, hex(&digest));
        }
    }
}

/// One checksum over a whole tree listing.
pub fn checksum(tree: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (path, digest) in tree {
        hasher.update(path.as_bytes());
        hasher.update(b"\0");
        hasher.update(digest.as_bytes());
        hasher.update(b"\n");
    }
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// `tree` with every path component renamed by `rename`, for expected results.
pub fn renamed(
    tree: &BTreeMap<String, String>,
    rename: impl Fn(&str) -> String,
) -> BTreeMap<String, String> {
    tree.iter()
        .map(|(path, digest)| {
            let path: Vec<String> = path.split('/').map(&rename).collect();
            (path.join("/"), digest.clone())
        })
        .collect()
}

/// Renames a name's stem by `pairs`, keeping the extension, like [`mapping`] does.
pub fn by_stem(pairs: &[(&str, &str)]) -> impl Fn(&str) -> String {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    move |name: &str| {
        let (stem, ext) = name
            .rsplit_once('.')
            .map_or((name, None), |(s, e)| (s, Some(e)));
        let stem = pairs
            .iter()
            .find(|(from, _)| from == stem)
            .map_or(stem, |(_, to)| to.as_str());
        ext.map_or(stem.to_owned(), |ext| format!("{stem}.{ext}"))
    }
}

/// Mounts a fresh case-sensitive APFS disk image and detaches it on drop.
pub struct CaseSensitiveVolume {
    _dir: tempfile::TempDir,
    pub mount: PathBuf,
}

impl CaseSensitiveVolume {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let image = dir.path().join("nc-test.dmg");
        let mount = dir.path().join("mnt");
        std::fs::create_dir(&mount).expect("mkdir");
        let run = |args: &[&str]| {
            let status = std::process::Command::new("hdiutil")
                .args(args)
                .stdout(std::process::Stdio::null())
                .status()
                .expect("hdiutil");
            assert!(status.success(), "hdiutil {args:?}");
        };
        let (image_s, mount_s) = (
            image.to_str().expect("utf-8"),
            mount.to_str().expect("utf-8"),
        );
        run(&[
            "create",
            "-size",
            "50m",
            "-fs",
            "Case-sensitive APFS",
            "-volname",
            "nc-test",
            "-type",
            "UDIF",
            image_s,
        ]);
        run(&["attach", "-nobrowse", "-mountpoint", mount_s, image_s]);
        Self { _dir: dir, mount }
    }
}

impl Drop for CaseSensitiveVolume {
    fn drop(&mut self) {
        let detach = |force: bool| {
            let mut command = std::process::Command::new("hdiutil");
            command.arg("detach").arg(&self.mount);
            if force {
                command.arg("-force");
            }
            command
                .stdout(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        if !detach(false) {
            detach(true);
        }
    }
}

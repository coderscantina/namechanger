//! Deterministic fixture trees (decision 0009). Each set is described in memory, written to
//! `<out>/<set>/` with fixed mtimes, and read back into `<out>/<set>.manifest`, so two runs of
//! the same commit give the same manifest digest.

mod audio;
mod jpeg;
mod pdf;
mod sets;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Set {
    /// Edge cases for tests: Unicode, case-only, swaps, a cycle, packages, hidden files, dates.
    Correctness,
    /// Photos, music, scans, downloads and episodes with real metadata, for the app demo.
    Demo,
    /// 100,000 files in a nested tree, 10,000 of them JPEGs with EXIF, for the targets.
    Capacity,
}

impl Set {
    pub const ALL: [Self; 3] = [Self::Correctness, Self::Demo, Self::Capacity];

    pub fn name(self) -> &'static str {
        match self {
            Self::Correctness => "correctness",
            Self::Demo => "demo",
            Self::Capacity => "capacity",
        }
    }

    fn tree(self) -> Tree {
        match self {
            Self::Correctness => sets::correctness(),
            Self::Demo => sets::demo(),
            Self::Capacity => sets::capacity(),
        }
    }
}

/// What one generator run wrote.
#[derive(Debug)]
pub struct Generated {
    pub root: PathBuf,
    pub manifest: PathBuf,
    /// SHA-256 of the manifest, the one number to compare between runs.
    pub digest: String,
    pub entries: usize,
    pub elapsed: Duration,
}

/// Writes `set` to `<out>/<set>/` and its manifest next to it. An earlier tree of the set is
/// overwritten in place and pruned of entries the set no longer has; a directory there without
/// a manifest is refused, so nothing else gets deleted.
pub fn generate(set: Set, out: &Path) -> io::Result<Generated> {
    let started = Instant::now();
    let root = out.join(set.name());
    let manifest = out.join(format!("{}.manifest", set.name()));
    if root.exists() && !manifest.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "{} exists and is not a generated fixture tree",
                root.display()
            ),
        ));
    }
    set.tree().write(&root)?;
    let listing = list(&root)?;
    fs::write(&manifest, &listing)?;
    Ok(Generated {
        root,
        manifest,
        digest: hex(&Sha256::digest(listing.as_bytes())),
        entries: listing.lines().count(),
        elapsed: started.elapsed(),
    })
}

/// 2024-09-01 12:00:00 UTC. Entries without their own time get this plus one minute per entry.
const BASE: u64 = 1_725_192_000;

pub(crate) enum Node {
    File(Vec<u8>),
    Dir,
    Symlink(&'static str),
}

/// A set in memory, keyed by relative path with `/` separators.
#[derive(Default)]
pub(crate) struct Tree {
    entries: BTreeMap<String, (Node, u64)>,
}

impl Tree {
    fn next_time(&self) -> u64 {
        BASE + 60 * self.entries.len() as u64
    }

    pub(crate) fn file(&mut self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        let time = self.next_time();
        self.file_at(path, bytes, time);
    }

    /// A file with its mtime in Unix seconds.
    pub(crate) fn file_at(
        &mut self,
        path: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
        mtime: u64,
    ) {
        self.insert(path.into(), Node::File(bytes.into()), mtime);
    }

    pub(crate) fn dir(&mut self, path: impl Into<String>) {
        let time = self.next_time();
        self.insert(path.into(), Node::Dir, time);
    }

    pub(crate) fn symlink(&mut self, path: impl Into<String>, target: &'static str) {
        self.insert(path.into(), Node::Symlink(target), 0);
    }

    fn insert(&mut self, path: String, node: Node, mtime: u64) {
        let previous = self.entries.insert(path, (node, mtime));
        assert!(previous.is_none(), "a fixture path is listed twice");
    }

    /// Removes what an earlier tree has and this one does not, and every symlink, so that
    /// rewriting the rest in place yields this tree. Much faster than deleting 100k files.
    fn prune(&self, root: &Path, dirs: &BTreeMap<&str, u64>) -> io::Result<()> {
        let mut existing = Vec::new();
        collect(root, Path::new(""), &mut existing)?;
        // Parents come before their children, so a removed folder is skipped below.
        existing.sort();
        let mut removed: Option<PathBuf> = None;
        for relative in existing {
            if removed
                .as_ref()
                .is_some_and(|dir| relative.starts_with(dir))
            {
                continue;
            }
            let path = root.join(&relative);
            let meta = fs::symlink_metadata(&path)?;
            let key = relative.to_str().unwrap_or_default();
            let keep = if meta.is_dir() {
                dirs.contains_key(key)
            } else {
                !meta.is_symlink() && matches!(self.entries.get(key), Some((Node::File(_), _)))
            };
            if !keep {
                if meta.is_dir() {
                    fs::remove_dir_all(&path)?;
                    removed = Some(relative);
                } else {
                    fs::remove_file(&path)?;
                }
            }
        }
        Ok(())
    }

    fn write(&self, root: &Path) -> io::Result<()> {
        // Every parent folder, implicit ones at BASE.
        let mut dirs: BTreeMap<&str, u64> = BTreeMap::from([("", BASE)]);
        for (path, (node, mtime)) in &self.entries {
            let mut parent = path.as_str();
            while let Some((up, _)) = parent.rsplit_once('/') {
                dirs.entry(up).or_insert(BASE);
                parent = up;
            }
            if matches!(node, Node::Dir) {
                dirs.insert(path, *mtime);
            }
        }
        if root.exists() {
            self.prune(root, &dirs)?;
        }
        for dir in dirs.keys() {
            fs::create_dir_all(root.join(dir))?;
        }
        let files: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(path, (node, mtime))| match node {
                Node::File(bytes) => Some((path, bytes, *mtime)),
                _ => None,
            })
            .collect();
        parallel(&files, |(path, bytes, mtime)| {
            let mut file = File::create(root.join(path))?;
            file.write_all(bytes)?;
            file.set_modified(time(*mtime))
        })?;
        for (path, (node, _)) in &self.entries {
            if let Node::Symlink(target) = node {
                std::os::unix::fs::symlink(target, root.join(path))?;
            }
        }
        // Deepest first, after every entry exists, so nothing touches a folder's mtime later.
        for (dir, mtime) in dirs.iter().rev() {
            File::open(root.join(dir))?.set_modified(time(*mtime))?;
        }
        Ok(())
    }
}

fn time(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// One line per entry in byte order of the path read back from disk:
/// `f <sha256> <mtime> <path>`, `d - <mtime> <path>/`, `l <sha256 of target> - <path>`.
fn list(root: &Path) -> io::Result<String> {
    let mut paths = Vec::new();
    collect(root, Path::new(""), &mut paths)?;
    paths.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
    let lines = parallel(&paths, |relative| {
        let path = root.join(relative);
        let meta = fs::symlink_metadata(&path)?;
        let shown = relative
            .to_str()
            .ok_or_else(|| io::Error::other("fixture paths are UTF-8"))?;
        let mtime = || -> io::Result<u64> {
            Ok(meta
                .modified()?
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_secs())
        };
        Ok(if meta.is_symlink() {
            format!(
                "l {} - {shown}\n",
                hex(&Sha256::digest(
                    fs::read_link(&path)?.as_os_str().as_bytes()
                ))
            )
        } else if meta.is_dir() {
            format!("d - {} {shown}/\n", mtime()?)
        } else {
            format!(
                "f {} {} {shown}\n",
                hex(&Sha256::digest(fs::read(&path)?)),
                mtime()?
            )
        })
    })?;
    Ok(lines.concat())
}

/// `work` on every item across all cores, results in item order.
fn parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> io::Result<R> + Sync,
) -> io::Result<Vec<R>> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> = items
            .chunks(chunk)
            .map(|chunk| scope.spawn(|| chunk.iter().map(&work).collect::<io::Result<Vec<R>>>()))
            .collect();
        let mut results = Vec::with_capacity(items.len());
        for worker in workers {
            results.extend(
                worker
                    .join()
                    .map_err(|_| io::Error::other("fixture worker panicked"))??,
            );
        }
        Ok(results)
    })
}

fn collect(root: &Path, relative: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            collect(root, &path, out)?;
        }
        out.push(path);
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

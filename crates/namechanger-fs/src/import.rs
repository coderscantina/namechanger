//! Import: turns the paths a user drops or passes into items, and streams them in batches so the
//! list fills while a large folder is still being read.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use jiff::Timestamp;
use namechanger_core::{FileId, Item, ItemKind};
use namechanger_meta::{CancelToken, Cancelled};

/// Most items a worker collects before it sends them, so a huge flat folder still streams.
const BATCH: usize = 1024;
/// Most items the caller merges from the channel into one `on_batch` call.
const MERGE: usize = 16 * BATCH;
const MAX_WORKERS: usize = 16;

/// Folder suffixes that count as packages where the system cannot say (Linux, or a failed UTI
/// lookup on macOS). Compared ignoring ASCII case.
const PACKAGE_SUFFIXES: [&str; 20] = [
    "app",
    "appex",
    "bundle",
    "framework",
    "plugin",
    "kext",
    "xpc",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "logicx",
    "band",
    "pkg",
    "rtfd",
    "pages",
    "numbers",
    "key",
    "xcodeproj",
];

/// How paths become items. The default expands folders one level and skips hidden entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportOptions {
    /// A folder among the paths brings in what it contains instead of itself.
    pub expand_folders: bool,
    /// Expansion goes into every subfolder.
    pub subfolders: bool,
    /// Folders found while expanding are items too. Packages always are.
    pub include_folders: bool,
    /// Hidden entries (a leading dot, and on macOS the hidden flag) are imported while expanding.
    /// A hidden path passed in directly is always imported.
    pub hidden: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            expand_folders: true,
            subfolders: false,
            include_folders: false,
            hidden: false,
        }
    }
}

/// A path or folder entry that could not be read. The rest of the import goes on.
#[derive(Debug, thiserror::Error)]
#[error("{}: {source}", path.display())]
pub struct ImportError {
    pub path: PathBuf,
    #[source]
    pub source: io::Error,
}

#[derive(Debug, Default)]
pub struct ImportReport {
    /// Items passed to `on_batch`.
    pub added: usize,
    /// Items skipped because their path was already in `seen`.
    pub duplicates: usize,
    pub errors: Vec<ImportError>,
}

/// Imports `paths` and hands the new items to `on_batch` as they are found, in no particular
/// order (sort them afterwards). Folders are read in parallel; `on_batch` runs on the calling
/// thread, which this blocks until every folder is read.
///
/// A file, link or package path is one item, a folder path is one item or its contents (see
/// [`ImportOptions`]). Links are items themselves and are never followed. Every item remembers
/// the path it was imported through as its `root`.
///
/// `seen` holds the paths already in the list; an item whose path is in it is skipped, and new
/// paths are added to it. Keep it across imports, and drop paths from it when their rows leave
/// the list or get renamed.
///
/// A cancel stops the walk within one folder entry. Batches already handed over stay valid.
pub fn import<P: AsRef<Path>>(
    paths: &[P],
    options: ImportOptions,
    seen: &mut HashSet<PathBuf>,
    cancel: &CancelToken,
    mut on_batch: impl FnMut(Vec<Item>),
) -> Result<ImportReport, Cancelled> {
    let mut report = ImportReport::default();
    let mut given = HashSet::new();
    let mut jobs = Vec::new();
    for path in paths {
        let path = path.as_ref();
        match std::path::absolute(path) {
            Ok(path) if given.insert(path.clone()) => jobs.push(Job::Path(path)),
            Ok(_) => {}
            Err(source) => report.errors.push(ImportError {
                path: path.to_owned(),
                source,
            }),
        }
    }
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(MAX_WORKERS);
    let queue = Queue::new(jobs);

    std::thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        for _ in 0..workers {
            let worker = Worker {
                queue: &queue,
                options,
                cancel,
                sender: sender.clone(),
            };
            scope.spawn(move || worker.run());
        }
        drop(sender);

        let mut take = |message, items: &mut Vec<Item>| match message {
            Message::Items(batch) => items.extend(batch),
            Message::Error(error) => report.errors.push(error),
        };
        while let Ok(message) = receiver.recv() {
            let mut items = Vec::new();
            take(message, &mut items);
            while items.len() < MERGE {
                match receiver.try_recv() {
                    Ok(message) => take(message, &mut items),
                    Err(_) => break,
                }
            }
            let before = items.len();
            items.retain(|item| seen.insert(item.path.clone()));
            report.duplicates += before - items.len();
            if !items.is_empty() {
                report.added += items.len();
                on_batch(items);
            }
        }
    });

    if cancel.is_cancelled() {
        return Err(Cancelled);
    }
    Ok(report)
}

enum Job {
    /// A path the caller passed in.
    Path(PathBuf),
    /// A folder to expand, and the import root its entries belong to.
    Folder { path: PathBuf, root: Arc<Path> },
}

enum Message {
    Items(Vec<Item>),
    Error(ImportError),
}

/// Jobs waiting for a worker, and how many workers are busy. The walk is done when both are
/// empty, since only a busy worker can add jobs.
struct Queue {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    jobs: Vec<Job>,
    busy: usize,
}

impl Queue {
    fn new(jobs: Vec<Job>) -> Self {
        Self {
            state: Mutex::new(State { jobs, busy: 0 }),
            changed: Condvar::new(),
        }
    }

    fn next(&self, cancel: &CancelToken) -> Option<Job> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if cancel.is_cancelled() {
                return None;
            }
            if let Some(job) = state.jobs.pop() {
                state.busy += 1;
                return Some(job);
            }
            if state.busy == 0 {
                return None;
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn push(&self, jobs: &mut Vec<Job>) {
        if jobs.is_empty() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.jobs.append(jobs);
        self.changed.notify_all();
    }

    fn finish(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.busy -= 1;
        if state.busy == 0 {
            self.changed.notify_all();
        }
    }
}

struct Worker<'a> {
    queue: &'a Queue,
    options: ImportOptions,
    cancel: &'a CancelToken,
    sender: Sender<Message>,
}

impl Worker<'_> {
    fn run(&self) {
        let mut items = Vec::new();
        let mut jobs = Vec::new();
        while let Some(job) = self.queue.next(self.cancel) {
            match job {
                Job::Path(path) => self.path(path, &mut items, &mut jobs),
                Job::Folder { path, root } => self.folder(&path, &root, &mut items, &mut jobs),
            }
            self.flush(&mut items, &mut jobs);
            self.queue.finish();
        }
    }

    fn flush(&self, items: &mut Vec<Item>, jobs: &mut Vec<Job>) {
        self.queue.push(jobs);
        if !items.is_empty() {
            // The receiver only hangs up after every worker is done.
            let _ = self.sender.send(Message::Items(std::mem::take(items)));
        }
    }

    fn error(&self, path: PathBuf, source: io::Error) {
        let _ = self
            .sender
            .send(Message::Error(ImportError { path, source }));
    }

    fn path(&self, path: PathBuf, items: &mut Vec<Item>, jobs: &mut Vec<Job>) {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => return self.error(path, error),
        };
        let root: Arc<Path> = Arc::from(path.as_path());
        let kind = match kind(&path, &metadata) {
            ItemKind::Folder if self.options.expand_folders => {
                jobs.push(Job::Folder { path, root });
                return;
            }
            kind => kind,
        };
        match item(path.clone(), &metadata, kind, root) {
            Ok(item) => items.push(item),
            Err(error) => self.error(path, error),
        }
    }

    fn folder(&self, folder: &Path, root: &Arc<Path>, items: &mut Vec<Item>, jobs: &mut Vec<Job>) {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => return self.error(folder.to_owned(), error),
        };
        for entry in entries {
            if self.cancel.is_cancelled() {
                return;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.error(folder.to_owned(), error);
                    continue;
                }
            };
            let dotted = entry.file_name().as_encoded_bytes().first() == Some(&b'.');
            if dotted && !self.options.hidden {
                continue;
            }
            let path = entry.path();
            // Does not follow links.
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    self.error(path, error);
                    continue;
                }
            };
            if !self.options.hidden && hidden_flag(&metadata) {
                continue;
            }
            let kind = kind(&path, &metadata);
            if kind == ItemKind::Folder {
                if self.options.subfolders {
                    jobs.push(Job::Folder {
                        path: path.clone(),
                        root: Arc::clone(root),
                    });
                }
                if !self.options.include_folders {
                    continue;
                }
            }
            match item(path.clone(), &metadata, kind, Arc::clone(root)) {
                Ok(item) => items.push(item),
                Err(error) => self.error(path, error),
            }
            if items.len() >= BATCH {
                self.flush(items, jobs);
            }
        }
    }
}

fn kind(path: &Path, metadata: &Metadata) -> ItemKind {
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        ItemKind::Symlink
    } else if !file_type.is_dir() {
        ItemKind::File
    } else if is_package(path) {
        ItemKind::Package
    } else {
        ItemKind::Folder
    }
}

fn item(path: PathBuf, metadata: &Metadata, kind: ItemKind, root: Arc<Path>) -> io::Result<Item> {
    let modified = Timestamp::try_from(metadata.modified()?).map_err(io::Error::other)?;
    Ok(Item {
        path,
        id: FileId {
            dev: metadata.dev(),
            ino: metadata.ino(),
        },
        size: if kind == ItemKind::File {
            metadata.len()
        } else {
            0
        },
        modified,
        root,
        kind,
    })
}

fn has_package_suffix(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PACKAGE_SUFFIXES
                .iter()
                .any(|suffix| suffix.eq_ignore_ascii_case(extension))
        })
}

#[cfg(target_os = "macos")]
fn hidden_flag(metadata: &Metadata) -> bool {
    use std::os::darwin::fs::MetadataExt;
    /// `UF_HIDDEN` from `sys/stat.h`: Finder hides the entry.
    const UF_HIDDEN: u32 = 0x8000;
    metadata.st_flags() & UF_HIDDEN != 0
}

#[cfg(not(target_os = "macos"))]
fn hidden_flag(_metadata: &Metadata) -> bool {
    false
}

/// A folder whose content type conforms to `com.apple.package`, which covers bundles by suffix
/// and folders with the package bit. Falls back to the suffix list when the lookup fails.
#[cfg(target_os = "macos")]
fn is_package(path: &Path) -> bool {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSString, NSURL, NSURLContentTypeKey};
    use objc2_uniform_type_identifiers::{UTType, UTTypePackage};

    let Some(text) = path.to_str() else {
        return has_package_suffix(path);
    };
    let conforms = autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        let mut value = None;
        // SAFETY: `value` is a valid out pointer for the call, the key an immutable static.
        unsafe { url.getResourceValue_forKey_error(&mut value, NSURLContentTypeKey) }.ok()?;
        let content_type = value?.downcast::<UTType>().ok()?;
        // SAFETY: an immutable static UniformTypeIdentifiers exports.
        Some(content_type.conformsToType(unsafe { UTTypePackage }))
    });
    conforms.unwrap_or_else(|| has_package_suffix(path))
}

#[cfg(not(target_os = "macos"))]
fn is_package(path: &Path) -> bool {
    has_package_suffix(path)
}

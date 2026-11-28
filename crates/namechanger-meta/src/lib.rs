//! Metadata readers behind `namechanger_core::MetadataSource`: EXIF, audio tags, PDF info,
//! file metadata and hashes.
//!
//! [`Meta`] is the one source for a process. It reads only the field groups a rule list asks
//! for and caches the values by file identity, one entry per file: an entry whose size or mtime
//! no longer match is replaced on the next read. The app and the CLI share it behind an `Arc`;
//! [`Meta::clear`] empties it. [`Meta::load`] fills the cache for a batch on a bounded pool with progress
//! and cancellation; a preview then calls `fetch` and gets cache hits.
//!
//! Values are raw, as the `Value` contract in core defines them (aperture `2.8`, shutter
//! `0.004` seconds, focal length `35`). Core turns them into text (`f2.8`, `1-250`, `35mm`)
//! where it evaluates the parts.

mod audio;
mod exif;
mod fields;
mod file;
mod hash;
mod kind;
mod pdf;
mod time;

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use jiff::Timestamp;
use namechanger_core::metadata::HashAlgorithm;
use namechanger_core::{
    Field, FileId, Item, ItemKind, Metadata, MetadataError, MetadataSource, Value,
};

pub use hash::{HashError, hash_file, hash_reader};
pub use kind::kind_name;

use fields::FieldSet;

/// Most worker threads [`Meta::load`] starts, and so the most files it holds open at once.
const MAX_WORKERS: usize = 16;

/// Stops a load or a hash. Clones share the flag; workers check it before every file and every
/// 1 MiB chunk.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A snapshot of a running load, sent after every file and every hashed chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub files_done: usize,
    pub files_total: usize,
    /// Bytes hashed so far, counting files served from the cache as done. Zero without hash fields.
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the metadata load was cancelled")]
pub struct Cancelled;

/// Size and mtime of the file the values were read from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: Timestamp,
}

impl Stamp {
    fn of(item: &Item) -> Self {
        Self {
            size: item.size,
            modified: item.modified,
        }
    }
}

struct Entry {
    stamp: Stamp,
    values: Metadata,
    /// Fields read for this file, found or not, so a missing field is not read again.
    loaded: FieldSet,
}

impl Entry {
    fn new(stamp: Stamp) -> Self {
        Self {
            stamp,
            values: Metadata::default(),
            loaded: FieldSet::default(),
        }
    }
}

enum ReadError {
    Cancelled,
    Io(io::Error),
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The metadata source with its cache. Cheap to share: wrap it in an `Arc`.
#[derive(Default)]
pub struct Meta {
    cache: RwLock<HashMap<FileId, Entry>>,
}

impl Meta {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops every cached value, for a fresh import.
    pub fn clear(&self) {
        self.cache
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Reads `fields` of every item into the cache on at most 16 threads, each holding one
    /// file open at a time. Results come back in item order. `progress` runs on the worker
    /// threads. A cancel stops the workers within one hash chunk; what they finished stays
    /// cached.
    pub fn load(
        &self,
        items: &[Item],
        fields: &[Field],
        cancel: &CancelToken,
        progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<Vec<Result<Metadata, MetadataError>>, Cancelled> {
        let wanted = FieldSet::of(fields);
        let hashing = fields.iter().any(|field| matches!(field, Field::Hash(_)));
        let bytes_total = if hashing {
            items
                .iter()
                .filter(|item| item.kind == ItemKind::File)
                .map(|item| item.size)
                .sum()
        } else {
            0
        };
        let next = AtomicUsize::new(0);
        let files_done = AtomicUsize::new(0);
        let bytes_done = AtomicU64::new(0);
        let report = |files| {
            progress(Progress {
                files_done: files,
                files_total: items.len(),
                bytes_done: bytes_done.load(Ordering::Relaxed),
                bytes_total,
            })
        };
        let worker = || {
            let mut results = Vec::new();
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(index) else {
                    break;
                };
                if cancel.is_cancelled() {
                    break;
                }
                let mut hashed = 0;
                let result = self.fetch_with(item, fields, wanted, cancel, &mut |bytes| {
                    hashed += bytes;
                    bytes_done.fetch_add(bytes, Ordering::Relaxed);
                    report(files_done.load(Ordering::Relaxed));
                });
                let result = match result {
                    Ok(metadata) => Ok(metadata),
                    Err(ReadError::Cancelled) => break,
                    Err(ReadError::Io(error)) => Err(MetadataError(error.to_string())),
                };
                if hashing && item.kind == ItemKind::File {
                    // A cached or resized file still completes its share of the total.
                    bytes_done.fetch_add(item.size.saturating_sub(hashed), Ordering::Relaxed);
                }
                report(files_done.fetch_add(1, Ordering::Relaxed) + 1);
                results.push((index, result));
            }
            results
        };

        let workers = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .min(MAX_WORKERS)
            .min(items.len())
            .max(1);
        let mut slots: Vec<Option<Result<Metadata, MetadataError>>> =
            std::iter::repeat_with(|| None).take(items.len()).collect();
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers).map(|_| scope.spawn(worker)).collect();
            for handle in handles {
                // A panicking reader is a bug; surface it on the caller's thread.
                let results = handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                for (index, result) in results {
                    slots[index] = Some(result);
                }
            }
        });
        if cancel.is_cancelled() {
            return Err(Cancelled);
        }
        slots
            .into_iter()
            .map(|slot| slot.ok_or(Cancelled))
            .collect()
    }

    /// Serves `fields` from the cache and reads only the field groups it lacks.
    fn fetch_with(
        &self,
        item: &Item,
        fields: &[Field],
        wanted: FieldSet,
        cancel: &CancelToken,
        on_bytes: &mut dyn FnMut(u64),
    ) -> Result<Metadata, ReadError> {
        let stamp = Stamp::of(item);
        let pick = |entry: &Entry| -> Metadata {
            fields
                .iter()
                .filter_map(|&field| Some((field, entry.values.get(field)?.clone())))
                .collect()
        };
        let missing = {
            let cache = self.cache.read().unwrap_or_else(PoisonError::into_inner);
            match cache.get(&item.id).filter(|entry| entry.stamp == stamp) {
                Some(entry) if entry.loaded.covers(wanted) => return Ok(pick(entry)),
                Some(entry) => wanted.without(entry.loaded),
                None => wanted,
            }
        };
        let (values, covered) = read(item, missing, cancel, on_bytes)?;
        let mut cache = self.cache.write().unwrap_or_else(PoisonError::into_inner);
        let entry = cache.entry(item.id).or_insert_with(|| Entry::new(stamp));
        if entry.stamp != stamp {
            *entry = Entry::new(stamp);
        }
        for (field, value) in values.iter() {
            entry.values.insert(field, value.clone());
        }
        entry.loaded = entry.loaded.union(covered);
        Ok(pick(entry))
    }
}

impl MetadataSource for Meta {
    /// Reads synchronously and cannot be cancelled; run [`Meta::load`] first for batches and
    /// for hashes, so this serves the cache.
    fn fetch(&self, item: &Item, fields: &[Field]) -> Result<Metadata, MetadataError> {
        let result = self.fetch_with(
            item,
            fields,
            FieldSet::of(fields),
            &CancelToken::new(),
            &mut |_| {},
        );
        match result {
            Ok(metadata) => Ok(metadata),
            Err(ReadError::Io(error)) => Err(MetadataError(error.to_string())),
            Err(ReadError::Cancelled) => Err(MetadataError("cancelled".to_owned())),
        }
    }
}

const HASHES: [HashAlgorithm; 5] = [
    HashAlgorithm::Md5,
    HashAlgorithm::Sha1,
    HashAlgorithm::Sha256,
    HashAlgorithm::Sha512,
    HashAlgorithm::Crc32,
];

/// Reads the groups `missing` touches and returns their values and the fields now known.
/// Folders, packages and links have no content fields; those are known to be missing.
fn read(
    item: &Item,
    missing: FieldSet,
    cancel: &CancelToken,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<(Metadata, FieldSet), ReadError> {
    let content = item.kind == ItemKind::File;
    let mut values = Vec::new();
    let mut covered = FieldSet::default();

    type Reader = fn(File) -> io::Result<Metadata>;
    let groups: [(FieldSet, Reader); 3] = [
        (FieldSet::EXIF, exif::read),
        (FieldSet::AUDIO, |file| Ok(audio::read(file))),
        (FieldSet::PDF, |file| Ok(pdf::read(file))),
    ];
    for (group, reader) in groups {
        if missing.intersects(group) {
            if content {
                values.extend(reader(File::open(&item.path)?)?.iter().map(own));
            }
            covered = covered.union(group);
        }
    }

    let mut file_fields = missing.intersection(FieldSet::FILE);
    if file_fields.intersects(FieldSet::KIND) {
        file_fields = file_fields.union(FieldSet::KIND);
    }
    if !file_fields.is_empty() {
        values.extend(file::read(item, file_fields)?.iter().map(own));
        covered = covered.union(file_fields);
    }

    let algorithms: Vec<HashAlgorithm> = HASHES
        .into_iter()
        .filter(|&algorithm| missing.contains(Field::Hash(algorithm)))
        .collect();
    if !algorithms.is_empty() {
        if content {
            let digests = hash_file(&item.path, &algorithms, cancel, on_bytes).map_err(
                |error| match error {
                    HashError::Cancelled => ReadError::Cancelled,
                    HashError::Io(error) => ReadError::Io(error),
                },
            )?;
            values.extend(
                algorithms
                    .iter()
                    .zip(digests)
                    .map(|(&algorithm, digest)| (Field::Hash(algorithm), Value::Text(digest))),
            );
        }
        let hashed: Vec<Field> = algorithms.into_iter().map(Field::Hash).collect();
        covered = covered.union(FieldSet::of(&hashed));
    }
    Ok((values.into_iter().collect(), covered))
}

fn own((field, value): (Field, &Value)) -> (Field, Value) {
    (field, value.clone())
}

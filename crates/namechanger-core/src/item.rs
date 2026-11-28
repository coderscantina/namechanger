//! Items in the list and the filesystem facts core plans against. `namechanger-fs` fills them in.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// One file, folder or package in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Absolute path. A rename only changes its last component.
    pub path: PathBuf,
    pub id: FileId,
    /// Size in bytes. Zero for folders and packages.
    pub size: u64,
    pub modified: Timestamp,
    /// The folder or file the user imported this item through, shared by every item from it.
    pub root: Arc<Path>,
    pub kind: ItemKind,
}

/// File identity. With size and mtime it detects a file replaced or changed between preview and apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    File,
    Folder,
    /// A folder the system shows as one file (`.app`, `.photoslibrary`).
    Package,
    /// The link itself, never its target.
    Symlink,
}

/// How a volume compares names, reported per volume by `namechanger-fs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VolumeFacts {
    pub case_sensitive: bool,
    /// APFS and HFS+ treat NFC and NFD spellings of a name as the same name.
    pub normalization_insensitive: bool,
}

/// The platform whose name rules apply. Also recorded in the journal header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Macos,
    Linux,
}

impl Platform {
    /// The platform this build runs on.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Linux
        }
    }
}

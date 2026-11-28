//! One step of a plan on disk: the identity check and the exclusive rename.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

/// Why a step did not run.
#[derive(Debug, thiserror::Error)]
pub enum Reason {
    #[error("the file is gone")]
    Missing,
    #[error("the file was replaced or changed since the preview")]
    Changed,
    #[error("an entry with the new name appeared")]
    TargetExists,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// A step that stopped an apply, or that undo, redo or recovery skipped.
#[derive(Debug, thiserror::Error)]
#[error("step {step}, {} to {}: {reason}", from.display(), to.display())]
pub struct StepFailure {
    pub step: u64,
    pub from: PathBuf,
    pub to: PathBuf,
    pub reason: Reason,
}

/// What the source of a step must still be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Expect {
    pub dev: u64,
    pub ino: u64,
    /// Size and mtime, for files whose preview data is at hand. Folders change their mtime
    /// as their contents are renamed, so they and journal replays check identity only.
    pub unchanged: Option<(u64, Timestamp)>,
}

/// Fails unless `from` is the expected file, unchanged. Never follows a symlink.
pub(crate) fn check(from: &Path, expect: &Expect) -> Result<(), Reason> {
    let meta = std::fs::symlink_metadata(from).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Reason::Missing,
        _ => Reason::Io(error),
    })?;
    if meta.dev() != expect.dev || meta.ino() != expect.ino {
        return Err(Reason::Changed);
    }
    if let Some((size, modified)) = expect.unchanged {
        let mtime = Timestamp::new(meta.mtime(), meta.mtime_nsec() as i32).ok();
        if meta.len() != size || mtime != Some(modified) {
            return Err(Reason::Changed);
        }
    }
    Ok(())
}

/// Renames `from` to `to`, failing with [`Reason::TargetExists`] instead of replacing an
/// entry at `to`.
pub(crate) fn rename_exclusive(from: &Path, to: &Path) -> Result<(), Reason> {
    let c = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::from);
    let (from, to) = (c(from)?, c(to)?);
    // SAFETY: both paths are NUL-terminated and only read.
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    // SAFETY: as above; AT_FDCWD resolves relative paths like rename(2).
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    Err(match error.raw_os_error() {
        Some(libc::EEXIST) => Reason::TargetExists,
        Some(libc::ENOENT) => Reason::Missing,
        _ => Reason::Io(error),
    })
}

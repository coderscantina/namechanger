//! How a folder's volume compares names, and the entries core checks new names against.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use namechanger_core::{Folder, VolumeFacts};

/// The facts of the volume holding `folder`.
///
/// macOS asks `pathconf(_PC_CASE_SENSITIVE)` and treats APFS and HFS+ as
/// normalization-insensitive. Linux assumes case-sensitive, exact bytes, except on filesystems
/// that fold case (FAT, exFAT, NTFS, SMB) and in ext4 or f2fs folders with casefolding on. When
/// unsure, it reports the stricter comparison: more names count as equal, so a clash is never
/// missed.
pub fn volume_facts(folder: &Path) -> io::Result<VolumeFacts> {
    let path = CString::new(folder.as_os_str().as_bytes())?;
    platform::facts(&path)
}

/// The [`Folder`] core compares new names in `path` against: its volume facts and the names of
/// every entry in it.
pub fn folder(path: &Path) -> io::Result<Folder> {
    let facts = volume_facts(path)?;
    let names = std::fs::read_dir(path)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Folder::new(facts, names))
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CStr, CString};
    use std::io;
    use std::mem::MaybeUninit;

    use namechanger_core::VolumeFacts;

    pub fn facts(path: &CString) -> io::Result<VolumeFacts> {
        // SAFETY: `path` is NUL-terminated; pathconf reads it only.
        let sensitive = unsafe { libc::pathconf(path.as_ptr(), libc::_PC_CASE_SENSITIVE) };
        let case_sensitive = match sensitive {
            1 => true,
            0 => false,
            _ => match io::Error::last_os_error().raw_os_error() {
                // The volume can't say: compare strictly.
                Some(libc::EINVAL) => false,
                _ => return Err(io::Error::last_os_error()),
            },
        };
        let mut stat = MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `stat` is written by statfs before it is read.
        if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: statfs returned 0, so it filled the struct.
        let stat = unsafe { stat.assume_init() };
        // SAFETY: the kernel NUL-terminates f_fstypename.
        let kind = unsafe { CStr::from_ptr(stat.f_fstypename.as_ptr()) };
        Ok(VolumeFacts {
            case_sensitive,
            normalization_insensitive: matches!(kind.to_bytes(), b"apfs" | b"hfs"),
        })
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::ffi::CString;
    use std::io;
    use std::mem::MaybeUninit;

    use namechanger_core::VolumeFacts;

    /// `statfs` magic numbers of filesystems that compare names ignoring case.
    const CASE_FOLDING: [i64; 7] = [
        0x4d44,      // MSDOS_SUPER_MAGIC, vfat
        0x2011_bab0, // exFAT
        0x5346_544e, // NTFS (ntfs3)
        0x517b,      // SMB
        0xff53_4d42, // CIFS
        0xfe53_4d42, // SMB2
        0x6573_5546, // FUSE: ntfs-3g and others, unknown
    ];
    /// `FS_CASEFOLD_FL`, set on ext4 and f2fs folders created with `chattr +F`.
    const CASEFOLD_FLAG: libc::c_long = 0x4000_0000;

    pub fn facts(path: &CString) -> io::Result<VolumeFacts> {
        let mut stat = MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `stat` is written by statfs before it is read.
        if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: statfs returned 0, so it filled the struct.
        // `f_type` is `__fsword_t`, which is `i64` on glibc x64 and arm64 but not on every libc.
        #[allow(clippy::unnecessary_cast)]
        let kind = unsafe { stat.assume_init() }.f_type as i64;
        if CASE_FOLDING.contains(&kind) {
            return Ok(VolumeFacts {
                case_sensitive: false,
                normalization_insensitive: true,
            });
        }
        let folded = casefolded(path);
        Ok(VolumeFacts {
            case_sensitive: !folded,
            // Casefolding also folds Unicode forms (NFD plus case folding).
            normalization_insensitive: folded,
        })
    }

    fn casefolded(path: &CString) -> bool {
        // SAFETY: `path` is NUL-terminated; the descriptor is closed below.
        let fd = unsafe {
            libc::open(
                path.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return false;
        }
        let mut flags: libc::c_long = 0;
        // SAFETY: FS_IOC_GETFLAGS writes one long into `flags`.
        let ok = unsafe { libc::ioctl(fd, libc::FS_IOC_GETFLAGS, &mut flags) } == 0;
        // SAFETY: `fd` is open and owned here.
        unsafe { libc::close(fd) };
        ok && flags & CASEFOLD_FLAG != 0
    }
}

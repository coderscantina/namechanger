//! Streamed file hashes. Every requested algorithm is fed from one read of the file, in 1 MiB
//! chunks, with the cancel token checked before each chunk.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use md5::Md5;
use namechanger_core::metadata::HashAlgorithm;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

use crate::CancelToken;

/// Read size per chunk. Large enough that syscalls and progress calls cost nothing next to
/// hashing, small enough that a cancel lands within about a millisecond.
const CHUNK: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum HashError {
    #[error("hashing was cancelled")]
    Cancelled,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Hashes the file at `path` with each of `algorithms` in one pass and returns lowercase hex
/// digests in the same order. `on_bytes` gets the length of every chunk read.
pub fn hash_file(
    path: &Path,
    algorithms: &[HashAlgorithm],
    cancel: &CancelToken,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<Vec<String>, HashError> {
    hash_reader(File::open(path)?, algorithms, cancel, on_bytes)
}

/// [`hash_file`] for any reader.
pub fn hash_reader(
    mut reader: impl Read,
    algorithms: &[HashAlgorithm],
    cancel: &CancelToken,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<Vec<String>, HashError> {
    let mut hashers: Vec<Hasher> = algorithms.iter().map(|&a| Hasher::new(a)).collect();
    let mut buffer = vec![0; CHUNK];
    loop {
        if cancel.is_cancelled() {
            return Err(HashError::Cancelled);
        }
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        for hasher in &mut hashers {
            hasher.update(&buffer[..read]);
        }
        on_bytes(read as u64);
    }
    Ok(hashers.into_iter().map(Hasher::finish).collect())
}

enum Hasher {
    Md5(Md5),
    Sha1(Sha1),
    Sha256(Sha256),
    Sha512(Sha512),
    Crc32(crc32fast::Hasher),
}

impl Hasher {
    fn new(algorithm: HashAlgorithm) -> Self {
        match algorithm {
            HashAlgorithm::Md5 => Self::Md5(Md5::new()),
            HashAlgorithm::Sha1 => Self::Sha1(Sha1::new()),
            HashAlgorithm::Sha256 => Self::Sha256(Sha256::new()),
            HashAlgorithm::Sha512 => Self::Sha512(Sha512::new()),
            HashAlgorithm::Crc32 => Self::Crc32(crc32fast::Hasher::new()),
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Md5(hasher) => hasher.update(bytes),
            Self::Sha1(hasher) => hasher.update(bytes),
            Self::Sha256(hasher) => hasher.update(bytes),
            Self::Sha512(hasher) => hasher.update(bytes),
            Self::Crc32(hasher) => hasher.update(bytes),
        }
    }

    fn finish(self) -> String {
        match self {
            Self::Md5(hasher) => hex(&hasher.finalize()),
            Self::Sha1(hasher) => hex(&hasher.finalize()),
            Self::Sha256(hasher) => hex(&hasher.finalize()),
            Self::Sha512(hasher) => hex(&hasher.finalize()),
            Self::Crc32(hasher) => format!("{:08x}", hasher.finalize()),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(bytes: &[u8]) -> Vec<String> {
        let algorithms = [
            HashAlgorithm::Md5,
            HashAlgorithm::Sha1,
            HashAlgorithm::Sha256,
            HashAlgorithm::Sha512,
            HashAlgorithm::Crc32,
        ];
        hash_reader(bytes, &algorithms, &CancelToken::new(), &mut |_| {}).unwrap()
    }

    #[test]
    fn known_digests_of_abc() {
        let digests = all(b"abc");
        assert_eq!(digests[0], "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(digests[1], "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            digests[2],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(digests[3].starts_with("ddaf35a193617aba"));
        assert_eq!(digests[4], "352441c2");
    }

    #[test]
    fn a_cancelled_token_stops_before_reading() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let result = hash_reader(&b"abc"[..], &[HashAlgorithm::Md5], &cancel, &mut |_| {});
        assert!(matches!(result, Err(HashError::Cancelled)));
    }
}

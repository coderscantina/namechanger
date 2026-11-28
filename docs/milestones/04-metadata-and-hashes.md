# Milestone 04: Metadata and hashes

## Outcome

`namechanger-meta` reads every metadata field the 1.0 parts use and computes the five hashes, reading only what a rule list asks for and caching results, so a 10k-photo batch shows EXIF dates after one pass and instantly after that.

## Dependencies and ownership

Requires 01. Platform owns `crates/namechanger-meta`. The `MetadataSource` trait lives in core; changes to it go to Core as a request.

## Work

1. Pick and pin the crates for EXIF (JPEG, HEIC, TIFF, the common RAW formats, MP4 and MOV creation dates), audio tags (ID3v2, FLAC, MP4, Ogg), PDF info and XMP, and the five hashes. Prefer small, pure-Rust, permissively licensed crates with no network code. Record each in the workspace with a one-line reason and its size cost.
2. Field-selective reads: EXIF reads headers only, never full images. Audio and PDF read only their metadata blocks.
3. File metadata on both platforms: size, kind (UTI on macOS, MIME by content and extension on Linux), created (`statx` birth time on Linux where available), modified, added (macOS only).
4. Hashes streamed with a large buffer, cancellable, reporting progress per file and bytes.
5. A cache keyed by file identity, size and mtime, shared by app and CLI within a process.
6. The parallel loader on a bounded thread pool, so 10k files never open 10k handles at once.

## Acceptance criteria

- Every field in the [rule model](../contracts/rule-model.md#parts) reads correctly from the generated fixtures, with formatting tests (aperture, shutter, focal length).
- Hashes match `shasum`, `md5` and a CRC32 reference on fixture files.
- EXIF date for 10k fixture JPEGs loads in at most 1.5 s cold on the floor machine; a second read is served from cache.
- Hashing 1 GB can be cancelled within 100 ms.
- The added crates keep the binary within its target, measured against the 02 baseline.

## Evidence and handoff

Report in `docs/evidence/m04-metadata-and-hashes.md` with crate list, size cost and timings. Consumed by 06, 07 and 09.

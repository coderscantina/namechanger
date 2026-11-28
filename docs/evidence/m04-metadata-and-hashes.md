# Milestone 04 evidence: metadata and hashes

## Setup

- Source: branch `task/m04-meta`, code commit `93504a2` on top of `8bd9c05`. This report and the AGENTS.md lines follow in the next commit.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1 (26B131), APFS (case-insensitive). This is not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, cargo 1.100.0. Release builds use the workspace profile (fat LTO, one codegen unit, strip, `opt-level = 3`).
- Fixture: `xtask::fixtures::generate(Set::Correctness, tempdir)`, manifest digest `2e145d6bc56cae1442263c71e0f8ccb1ded9da2d2fea3f70fa8db1ca5e499589`.

## Crates

| Crate | Version | License | Use | Release size cost |
| --- | --- | --- | --- | --- |
| kamadak-exif | 0.6.2 | BSD-2-Clause | EXIF in JPEG, TIFF-based RAW, HEIF | 27 KiB of code (cargo bloat); 100 KB file delta in a probe that also formats every tag |
| lofty | 0.25.5 | MIT OR Apache-2.0 | ID3v2, Vorbis comments, MP4 `ilst`, APE | 336 KiB of code (cargo bloat); 596 KB file delta in a probe |
| md-5, sha1, sha2, crc32fast | 0.11.0, 0.11.0, 0.11.2, 1.5.6 | MIT OR Apache-2.0 | The five hash parts | 17 KB for all five |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | Inflate for compressed PDF streams | 17 KB; already in the app through flate2 |
| objc2, objc2-foundation, objc2-uniform-type-identifiers | 0.6.5, 0.3.2, 0.3.2 | MIT, MIT, Zlib OR Apache-2.0 OR MIT | macOS kind (UTI) and date added | 17 KB; already in the app through gpui |
| infer, mime_guess | 0.22.0, 2.0.5 | MIT | Linux kind (MIME) | 132 KB, Linux only (measured on macOS) |

How the sizes were measured: one tiny release binary per crate in a scratch project, each calling the crate on a path from `argv` so LTO keeps the code, compared with a baseline that only reads the file (302,784 bytes). macOS rounds segments to 16 KiB, so small deltas show up as 16 to 17 KB. The `.text` numbers come from `cargo bloat --release --crates` on a probe that calls `Meta::load` with every field group.

Whole crate: a probe binary using core, jiff and nothing else is 667,280 bytes; the same probe calling `Meta::load` with every field group is 1,496,784 bytes. **`namechanger-meta` costs about 830 KB**, lofty about 600 KB of that. The only app release binary available is the in-progress 02 spike in the shared target dir, 15,187,456 bytes; adding 0.83 MB keeps it near 16 MB against the 25 MB stripped-binary target. That baseline is not a merged 02 result, so the comparison is indicative.

Rejected:

- lopdf 0.47: pulls AES, CBC, brotli, encoding_rs, rand and getrandom, and loads the whole document. The hand reader in `pdf.rs` reads the tail, the xref sections and four or five objects.
- nom-exif 3.8: pulls chrono, regex, tracing and geo types. kamadak-exif plus a 60-line `mvhd` reader covers the same formats we need.
- rayon for the loader: std scoped threads with an atomic index are 30 lines, bound the open handles to the worker count by construction, and add no dependency.

No crate in `cargo tree -p namechanger-meta` has network code.

## Results

| Criterion | Evidence | Result |
| --- | --- | --- |
| Every rule-model field reads correctly from the fixtures | `crates/namechanger-meta/tests/fixtures.rs`: all ten EXIF fields of `IMG_4821.JPG` (taken `2024-09-01T12:03:00Z` from 14:03 at +02:00), all eight audio fields of the FLAC and the MP3, all five PDF fields (created `2024-01-09T08:30:00Z`, 3 pages), all five file fields with `public.jpeg` and `public.folder`; no EXIF from `no exif.jpg`, a text file or a folder. `pdf.rs` unit tests cover a PDF 1.5 with object streams, a compressed xref stream with the PNG Up predictor and the title only in XMP | Pass on macOS |
| Formatting tests (aperture, shutter, focal length) | Meta returns raw numbers per the core `Value` contract (2.8, 0.004, 35) and the tests assert them. The text forms `f2.8`, `1-250`, `35mm` belong to core's part evaluation (milestone 03), which is where the formatting tests go | Not met in this milestone, see below |
| Hashes match `shasum`, `md5` and a CRC32 reference | `hashes_match_the_system_tools`: MD5 against `md5 -q` (`md5sum` on Linux), SHA-1/256/512 against `shasum -a`, CRC32 against a bitwise reference, on a JPEG, a FLAC, a PDF and a text file. CRC32 also checked by hand against macOS `crc32` and Python `zlib.crc32` (`d76645f3` for `IMG_4821.JPG`) | Pass |
| 10k EXIF dates cold at most 1.5 s on the floor machine, second read from cache | 121 ms cold, 6 ms warm on the M1 Pro (table below) | Pass on M1 Pro, floor machine not measured |
| Hashing 1 GB can be cancelled within 100 ms | Returns `Err(Cancelled)` 0.36 to 0.42 ms after the cancel (table below); `cancelling_stops_a_hash_and_caches_nothing_for_it` | Pass |
| Added crates keep the binary within target | About 830 KB on top of a 15.2 MB app binary, target 25 MB | Pass, indicative baseline |

## Timings

`cargo run --release -p namechanger-meta --example meta-bench -- exif 10000`, three runs, each a fresh process so the metadata cache starts empty. The 10,000 files are copies of the fixture JPEG written just before the load, so the **OS page cache is warm**; `purge` needs root and was not run. Stat calls to build the items are outside the timing, as `namechanger-fs` does them during import. 10 workers (one per core).

| Run | Cold, first load | Warm, from cache |
| --- | --- | --- |
| 1 | 121.1 ms | 6.2 ms |
| 2 | 121.7 ms | 5.4 ms |
| 3 | 121.3 ms | 6.4 ms |

`cargo run --release -p namechanger-meta --example meta-bench -- cancel 1024`: SHA-256 of a 1024 MiB file, cancelled 200 ms into the hash.

| Run | Cancel to return | Full hash, uncancelled |
| --- | --- | --- |
| 1 | 0.42 ms | 557 ms |
| 2 | 0.36 ms | 560 ms |
| 3 | 0.36 ms | 561 ms |

## Formats checked by hand

Converted from the fixtures with `sips` and `ffmpeg` 8 into a scratch dir and read through `Meta::fetch`:

- `sips -s format heic` and `-s format tiff`: all ten EXIF fields as in the JPEG; kind `public.heic`, `public.tiff`.
- `ffmpeg ... -metadata creation_time=2024-09-01T12:03:00Z` as `.mp4` and `.mov`: taken `2024-09-01T12:03:00Z` from `mvhd`; kind `public.mpeg-4`, `com.apple.quicktime-movie`.
- The FLAC re-encoded to Ogg Vorbis, Opus and AAC in M4A with tags copied: all eight audio fields; kind `org.xiph.ogg-audio`, `com.apple.m4a-audio`.
- A PDF from `cupsfilter` (Quartz PDFContext): created `2026-11-28T14:37:42Z`, matching `pdfinfo` (15:37:42 CET), 1 page, no title, as `pdfinfo` reports.

## Not verified

- Linux: no Linux target or Docker on this machine. The Linux kind path (infer, then mime_guess, then a text check) was type-checked and clippy-checked by compiling it on macOS with its cfg flipped in a scratch copy; it has never run. `statx` birth time comes from `std::fs::Metadata::created`, which uses `statx` on Linux. CI on `ubuntu-latest` will be the first run of `file_fields_for_a_file_and_a_folder` there.
- Real camera RAW files (DNG, CR2, NEF, ARW): no generated fixtures exist and personal files are off limits. They are TIFF-based and go through the same path as the `sips` TIFF, limited to the first 512 KiB.
- The floor machine (M1 Air) and a cold OS page cache.
- PNG and WebP EXIF are not read; the rule model does not ask for them.

## Follow-up: readable kind name

`FileField::Kind` still holds the type identifier (`com.adobe.pdf`, `application/pdf`), because the kind filter in `namechanger-fs` maps from it and core's `Field` and `Value` types stay as they are. `namechanger_meta::kind_name(identifier: &str) -> String` turns it into the name people read. On macOS it asks `UTType` for `localizedDescription`, which follows the system language ("PDF document", "PDF-Dokument"); types without a description (unknown extensions are dynamic types) give "Document", as Finder does. On Linux it uses a small table of common MIME types, else the MIME subtype. Tests cover pdf, jpeg, folder and an unknown type; the Linux table test has not run on Linux (see above).

## Follow-up: kind outputs the readable name

The File Metadata part with `field = "kind"` printed the identifier. It now prints the readable name. Core's `Field` gained `Field::TypeId` for the identifier; `FileField::Kind` returns `kind_name(identifier)`. `Meta` fills both from one lookup and caches both (the `FieldSet::KIND` pair). `FileField` is unchanged, so presets cannot name `TypeId`. The fs kind filter (`kind_of`, `filter_fields`) requests `Field::TypeId`. The inspector already lists `FileField::Kind`, so it shows the readable name without calling `kind_name`.

Checks on macOS 27.2.1 (Apple M1 Pro): `cargo +1.100.0 fmt --all --check`, `clippy --workspace --all-targets -- -D warnings`, `test --workspace` all pass. `kind_is_the_readable_name_of_the_type_identifier` asserts the PDF fixture's kind contains "PDF"; `file_fields_for_a_file_and_a_folder` asserts `Field::TypeId` is `public.jpeg` and `public.folder`. The Linux path is unverified (see above).

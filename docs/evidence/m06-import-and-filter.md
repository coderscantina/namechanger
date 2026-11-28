# Milestone 06 evidence: import and filter

## Setup

- Source: branch `task/m06-import`, code commit `042777b` on top of `ae03ced`. This report and the AGENTS.md lines follow in the next commit.
- Machine: Apple M1 Pro, 32 GB, 10 cores, macOS 27.2.1 (26B131), APFS (case-insensitive). This is not the M1 Air floor machine.
- Toolchain: Rust 1.100.0. Release builds use the workspace profile (fat LTO, one codegen unit, strip, `opt-level = 3`).
- Fixtures: correctness set from `xtask::fixtures::generate(Set::Correctness, tempdir)` in every test. Capacity set from `cargo run --release -p xtask -- fixtures capacity`, manifest digest `50e3f774debb79b11ba8f8624e05506ca6a04c65b9242ccc3778d6dd85c45352`, 101,100 entries (100,000 files in 1,100 folders) at `~/.cache/namechanger-fixtures/capacity/`.
- No new dependencies. `namechanger-fs` now uses jiff, regex, thiserror, unicode-normalization and, on macOS, objc2, objc2-foundation and objc2-uniform-type-identifiers (with its `UTCoreTypes` feature for the `UTTypePackage`, `UTTypeImage`, ... constants), all already pinned in the workspace.

## Commands

```sh
cargo test -p namechanger-fs
cargo run --release -p namechanger-fs --example import -- ~/.cache/namechanger-fixtures/capacity 5
```

## Results

| Criterion | Evidence | Result |
| --- | --- | --- |
| Import of 100k files recursively at most 1.5 s, first rows within 100 ms | Release example above: 99 to 131 ms total, first batch after 4.8 to 17.7 ms (table below) | Pass on M1 Pro, floor machine not measured |
| Packages, hidden files, symlinks and nested folders import as specified on the correctness set | `tests/import.rs`: `packages_are_one_item` (`Example.app` and `Holiday.photoslibrary` are one `Package` item each, `plain folder.app.backup` is a folder that expands), `hidden_entries_are_skipped_unless_enabled` (dot files and `.config/` skipped, imported with `hidden`, a hidden path passed directly always imported), `the_macos_hidden_flag_hides_an_entry` (`chflags hidden`), `links_are_items_and_never_followed` (link to file, link to folder, dangling link: three `Symlink` items, the folder link not expanded even when passed directly), `nested_folders_expand_one_level_or_all`, `a_path_is_added_once`, `every_item_remembers_its_root_and_unreadable_paths_are_reported` | Pass on macOS |
| Each filter has a test on fixtures, filtered-out items reported as excluded | `tests/filter.rs`: one test each for kind, name contains (NFC typed text finds the NFC and NFD `Café.txt`), size range, regex and EXIF date range (loaded through `Meta::load`), one for AND. Every test checks that `kept` and `excluded` together cover the list once | Pass on macOS |
| Natural sort puts `file2` before `file10` | `sort.rs` unit tests and `tests/sort.rs::name_order_is_natural` (`File1`, `file2`, `file02b`, `file10`) | Pass |
| Manual order, which the Serializer follows | `tests/sort.rs::the_serializer_follows_a_manual_order`: drag two rows, compose with a list-scope Serializer, numbers follow the dragged order | Pass |

## Timings

`cargo run --release -p namechanger-fs --example import`, recursive (`subfolders: true`), defaults otherwise. Run 1 is the first after building; the capacity set had been regenerated minutes earlier, so the folders were in the page cache for every run. A cold cache (after `sudo purge` or a reboot) was not measured.

| Run | First batch | Total | Items | Batches | Sort by name, after import |
| --- | --- | --- | --- | --- | --- |
| 1 | 17.7 ms | 130.8 ms | 100,000 | 78 | 161.8 ms |
| 2 | 4.8 ms | 102.9 ms | 100,000 | 199 | 158.5 ms |
| 3 | 5.6 ms | 100.2 ms | 100,000 | 176 | 159.1 ms |
| 4 | 5.7 ms | 99.2 ms | 100,000 | 183 | 156.3 ms |
| 5 | 5.5 ms | 100.6 ms | 100,000 | 177 | 155.6 ms |

The total includes the dedupe against the `seen` set. Sort is not an acceptance target; it is listed because the app sorts after every import.

## How it works

- `import` lstats every entry once (size, mtime, dev, ino and on macOS the `UF_HIDDEN` flag come from the same call) on up to 16 workers sharing one folder queue. Workers send a batch per folder, or every 1,024 entries in a large flat folder; the calling thread merges what is waiting, drops paths already in `seen` and calls `on_batch`. Arrival order is unspecified; the caller sorts.
- Packages: on macOS a folder whose `NSURLContentTypeKey` conforms to `com.apple.package`; when that lookup fails, and on Linux, a list of 20 suffixes (`app`, `bundle`, `photoslibrary`, ...).
- `ImportOptions`: `expand_folders` (a folder path brings its contents, default on), `subfolders` (default off), `include_folders` (folders met while expanding are items too, default off), `hidden` (default off). Packages and links are always items.
- Kind filter: folders and links by item kind, files and packages through the meta `file.kind` field. On macOS the UTI is mapped by conformance (`public.image`, `public.audio`, `public.movie` or `public.video`, then `public.text`, `public.composite-content`, `public.spreadsheet`, `public.presentation` for documents). On Linux the MIME type by its top level plus a list of document types.

## Not verified

- The floor machine (M1 Air 8 GB) and a cold page cache.
- Linux: the build target is not installed here. The Linux paths (suffix-only packages, dot-only hidden, MIME kind mapping) compile only behind `cfg` and have not been built or run.
- `.mkv` maps to video only where the system knows the Matroska UTI; on this machine `Show.Name.S01E02.1080p.mkv` resolved to kind other, so the kind test does not assert video.

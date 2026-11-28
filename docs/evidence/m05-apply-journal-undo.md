# Milestone 05 evidence: apply, journal and undo

## Setup

- Source: branch `task/m05-apply`, based on `ae03ced` (milestones 02 to 04 merged). The commit carrying this report holds the code measured.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, internal SSD, APFS (case-insensitive) for `$TMPDIR`. This is not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, `CARGO_TARGET_DIR=$HOME/.cache/namechanger-target`.
- Fixture: generated in temp dirs by the tests and the bench. No personal files.

## What was built

All in `crates/namechanger-fs`:

- `volume.rs`: `volume_facts(path)` and `folder(path)` (facts plus every entry name, for core's `Folder`). macOS: `pathconf(_PC_CASE_SENSITIVE)`, and `statfs` `f_fstypename` `apfs` or `hfs` means normalization-insensitive. Linux: `statfs` `f_type` for FAT, exFAT, NTFS, SMB, CIFS and FUSE means case- and normalization-insensitive, `FS_IOC_GETFLAGS` with `FS_CASEFOLD_FL` covers casefolded ext4 and f2fs folders, everything else is case-sensitive with exact bytes.
- `apply.rs`: the identity check (`lstat` dev and inode; size and nanosecond mtime for files) and the exclusive rename (`renamex_np(RENAME_EXCL)` on macOS, `renameat2(RENAME_NOREPLACE)` on Linux).
- `journal.rs`: `Journal::open(data_dir)`, `new_id`, `apply`, `pending_recovery`, `recover`, the writer (header and plan in one write, fsync of the file and the journal folder before the first rename, `done` lines buffered and written every 256 steps and at the end, footer, final fsync) and an exclusive `flock` on the entry while it is written, so another process sees it as in use, not interrupted.
- `history.rs`: `history` (newest first, from each entry's first line and 4 KB tail), `undo(Option<id>)`, `redo`, and pruning to the newest 100 after every write.
- `data_dir.rs`: `data_dir()` with `NAMECHANGER_DATA_DIR` as the override.

## Commands and results

```sh
cargo +1.100.0 fmt --all --check                                   # clean
cargo +1.100.0 clippy --workspace --all-targets -- -D warnings     # clean
cargo +1.100.0 test --workspace                                    # all pass, 1 ignored
cargo +1.100.0 test -p namechanger-fs --test apply -- --ignored    # 1 passed (hdiutil image)
cargo +1.100.0 test -p namechanger-fs --test recovery -- --nocapture
cargo +1.100.0 run --release -p namechanger-fs --example bench -- 10000
```

### Renames on APFS and case-sensitive APFS

`swaps_cycles_case_and_nested_renames_on_the_temp_volume` and, with `--ignored`, `swaps_cycles_case_and_nested_renames_on_case_sensitive_apfs` run the same scenarios: a swap, a three-file cycle, a case-only rename, and a folder listed before its own file with both renamed. The case-sensitive run adds a swap of `a.txt` and `A.txt`. Each scenario applies, undoes and redoes, and compares the whole tree (names and SHA-256 of contents) after each step. The image is made with `hdiutil create -size 50m -fs "Case-sensitive APFS"`, attached with `-nobrowse -mountpoint` into a temp dir, and detached on drop (with `-force` as fallback); `hdiutil info` lists no `nc-test` image after the run. Facts reported: temp dir `case_sensitive: false, normalization_insensitive: true`; the image `true, true`.

### A target created after validation

`a_target_created_after_the_preview_is_never_overwritten` plans `a→b, c→d, e→f`, then writes `d.txt` with `late`. Apply returns `Error::Stopped { done: 1, failure: step 2 ..., TargetExists }`, `d.txt` still holds `late`, `c` and `e` are untouched, the entry's footer is `{"stopped":2,...}`, and `undo` of the entry puts `a.txt` back.

### Crash test log

`recovery.rs` creates 10,000 files `f00000.txt` to `f09999.txt` and upper-cases each stem, a case-only rename that hops through a temp name: 20,000 steps. The test hook `ApplyOptions::crash_after = Some(12345)` returns after step 12,345 without writing the 57 buffered `done` lines or the footer, leaving one file under its temp name. A fresh `Journal` lists the entry in `pending_recovery`, then recovers it:

```
Finish: crashed after 12345 of 20000 steps, 1 temp name, recovery ran 7655 steps in 890 ms; tree 1e5250b3a0aaf866 before, 917c21461c8600a0 crashed, aa590dd009060bb2 after
Rollback: crashed after 12345 of 20000 steps, 1 temp name, recovery ran 12345 steps in 1674 ms; tree 1e5250b3a0aaf866 before, 7ec732fc8419ca95 crashed, 1e5250b3a0aaf866 after
```

(Debug build. Checksums are over the sorted listing of names and content digests, truncated to 16 hex digits. The crashed checksum differs per run because the temp name holds the journal id.) After Rollback the tree equals the original exactly; after Finish it equals the expected upper-cased tree exactly. Both have 10,000 entries, no temp name, nothing skipped, and no pending entry left.

Recovery finds the 57 unwritten steps by scanning the plan backwards from the end and looking up each step's inode in its folder listing (read once per folder): the last step whose file sits at its exact target name marks where the run got to. Scanning from the end keeps folder paths valid, since a folder is renamed after its contents.

### Undo after restart

`undo_after_reopening_restores_names_and_rules_and_redo_reapplies` applies two entries, drops the `Journal`, opens a new one, and undoes twice (each returns the preset TOML of the entry it reverses, the tree matches the original), then redoes twice (tree matches the applied state). The history then reads `Redo, Redo, Undo, Undo, Apply, Apply`. `undo_skips_and_reports_files_changed_since` replaces one renamed file and checks undo skips it with `Reason::Changed` and reverses the other. `the_history_keeps_the_newest_entries` writes 103 entries and finds the newest 100.

### Timings (release, local APFS)

Three runs of `cargo run --release -p namechanger-fs --example bench -- 10000`:

| Batch | Steps | Apply (ms) | Undo (ms) |
| --- | --- | --- | --- |
| Plain rename (`-done` suffix) | 10,000 | 821, 860, 839 | 780, 784, 775 |
| Case-only (upper case) | 20,000 | 1581, 1559, 1588 | 1622, 1595, 1588 |

The 2 s target for 10k renames holds with room on this machine (about 0.84 s). The cost is the filesystem: a Python loop doing only `lstat` and `rename` on the same 10k files takes 808 ms, so the journal and checks add about 4 %. A case-only batch is two renames per file and takes about 1.6 s here; on the slower floor machine it may pass 2 s.

## Not verified

- Linux: no Linux target or Docker on this machine. `renameat2`, the `statfs` magic numbers and the casefold ioctl are written behind `cfg(target_os = "linux")` but never compiled or run. The ext4 half of the case-sensitive criterion is open until CI on `ubuntu-latest` runs `cargo test -p namechanger-fs` (the APFS-image test is macOS only and ignored).
- The M1 Air floor machine: timings above are from an M1 Pro.
- A real power loss: the crash hook simulates a killed process (unwritten buffer lost). Lines written but not fsynced survive a process kill but not a power loss; recovery's inode scan covers either case as long as the plan lines were fsynced, which happens before the first rename.
- Volumes without `RENAME_EXCL` support (some SMB and FAT mounts on macOS): the rename fails with the OS error and the apply stops. Not tested.

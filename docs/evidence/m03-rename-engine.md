# Milestone 03 evidence: rename engine

## Setup

- Source: branch `task/m03-engine` on `8bd9c05`. Code commits `2c2ae75` (engine) and `95baf8e` (benchmark); this report follows them.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, APFS (case-insensitive). This is not the M1 Air floor machine. Both use the same Firestorm performance cores, so single-thread numbers should be close, but the floor machine was not measured.
- Toolchain: Rust 1.100.0. Stack: jiff 1.0.3, regex 1.13.2, unicode-normalization 0.1.26, unicode-segmentation 1.13.3. No new dependencies; `xtask` now depends on `namechanger-core`.
- Release profile from the workspace: `lto = "fat"`, `codegen-units = 1`, `opt-level = 3`.

## Checks

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` | Pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass |
| `cargo test --workspace` | Pass, 69 tests: core 21 unit, 16 compose, 10 plan, 6 scan, 9 preset, 3 journal; xtask 1 bench, 2 fixtures |

## Acceptance criteria

| Criterion | Evidence | Result |
| --- | --- | --- |
| Every composition example in the rule model contract passes | `contract_composition_examples` in `crates/namechanger-core/tests/compose.rs`, all five rows | Pass, after fixing the second example (below) |
| Table tests per part and change, with NFD input, combining marks and emoji | Changes: `find_replace`, `regex_replace`, `insert`, `move_span`, `transform`, `truncate`, `remove_characters`, `reformat_date` in `src/changes.rs`. Parts: `date_part_sources`, `serializer_numbers_display_order_per_list_or_folder`, `metadata_parts_format_their_fields` (EXIF, audio, PDF, file, hash through a `MetadataSource` double), `smart_extract_part`, `path_component_part`, `extension_part_modes_and_double_extensions`, `text_and_original_keep_unicode_as_given` in `tests/compose.rs`; built-in patterns and pick by example in `src/smart.rs`; tokens in `src/datefmt.rs` | Pass |
| The scan reports the right formats and counts on the dated fixtures and resolves the ambiguous group | `tests/scan.rs` uses the names of `dates/dmy`, `dates/mdy`, `dates/ambiguous` and `dates/formats` from `crates/xtask/src/fixtures/sets.rs`: DMY 3 files, MDY 2, the ambiguous folder alone is reported for the user to pick, the whole `dates/` batch settles it as `DD.MM.YYYY` with 5 files, every format in `formats/` is found once (`D MMM YYYY` twice), `31.02.2024`, `2024-13-01` and `1.2.3` are not dates | Pass |
| Plans for swaps, a three-file cycle, case-only renames and nested folders order correctly | `tests/plan.rs`: swap and three-file cycle break at their first member through `.namechanger-J-n`, a chain runs from its free end, case-only and NFD to NFC renames hop on both volume kinds, a case swap on a case-sensitive volume orders its hops, nested folders go deepest first | Pass |
| Collisions on case-insensitive volumes are detected and not on case-sensitive ones | `collisions_follow_the_volume_comparison` (the `collision/` fixture names plus a case pair and an NFC/NFD pair), `entries_outside_the_batch_block_and_unknown_folders_compare_strictly`, `make_unique_counts_past_taken_names_in_display_order`, `a_plan_is_refused_while_conflicts_remain` | Pass |
| 10k name-only compositions take at most 8 ms on the floor machine | Benchmark below: 0.66 ms (identity list) and 2.33 ms (typical list) on the M1 Pro. A deliberately heavy eight-row list takes 8.97 ms | Met for typical lists on this machine; the floor machine is not measured |

## Benchmark

`cargo run --release -p xtask -- bench` on `95baf8e`. Items are built in memory with the capacity set's names (`IMG_NNNNN.JPG` every tenth, else `file NNNNN draft.txt`, 100 per folder), so no disk IO is timed. Median and fastest of 51 runs for 10k, 11 runs for 100k. `compose` is names, warnings and per-row validation; `preview` adds the conflict check against one `Folder` per parent folder (built once, outside the timing).

| List | Rows | compose median | preview median |
| --- | --- | --- | --- |
| original (Original Name, Extension) | 10,000 | 0.66 ms | 2.40 ms |
| typical (Find & Replace, Text, Serializer, Extension lowercase) | 10,000 | 2.33 ms | 5.35 ms |
| heavy (Path Component, Regex, Remove Characters accents and punctuation, Capitalize, folder Serializer, Reformat Date, Truncate) | 10,000 | 8.97 ms | 12.12 ms |
| original | 100,000 | 6.67 ms | 30.30 ms |
| typical | 100,000 | 22.99 ms | 52.83 ms |
| heavy | 100,000 | 89.92 ms | 119.28 ms |

Where the heavy list's time goes, measured one rule at a time over the 0.66 ms identity cost: Regex replace with a capture group about 3.2 ms, Capitalize about 2.3 ms (Unicode word segmentation), Path Component and the folder Serializer about 1.1 ms each, Remove Characters about 1.5 ms. Two fixes came out of that: Remove Characters skips NFD and NFC on ASCII text (4.2 ms down to 0.7 ms), and the folder Serializer counts consecutive rows of one folder without a map lookup. The conflict check costs 2 to 3 ms per 10k rows, mostly building comparison keys.

## Contract decisions written into the docs

- The second composition example said `Holiday Report 2024-09-01.pdf` for `09.01.2024` read as `DD.MM.YYYY`. Day first, that is 9 January (the fixture PDF's creation date agrees), so the example now reads `Holiday Report 2024-01-09.pdf`.
- Make unique is a `make_unique` Whole name change kind, evaluated on every preview against the folder facts, after the other Whole name changes. This adds a kind to preset schema 1 without a schema bump (nothing is released yet) and `fixtures/presets/schema-1.toml` gained the row.
- Conflict keys use NFC only on normalization-insensitive volumes and exact bytes elsewhere, so NFC and NFD names do not clash on ext4. Unknown folders compare strictly with no entries.
- Only renamed rows are validated. Non-UTF-8 original names are a conflict.
- Packages always split their suffix; folders only with the setting. A trailing dot is no extension. A disabled Extension part keeps the original extension.
- Every part that falls back warns; unreadable metadata warns once per row.
- The scan also checks the month-first twins `MM.DD.YYYY`, `MM.DD.YY` and `DD/MM/YYYY`, takes evidence both ways, and reports two-digit `01.09.24` as ambiguous when nothing settles it.
- Date tokens: longest token wins, `''` is a quote, a trailing unquoted `Z` prints UTC with the `Z`, `YY` pivots at 70, fields without a format use `YYYY-MM-DD`.
- Remove Characters always collapses whitespace runs and trims, in the fixed order accents, brackets, punctuation, spaces.
- File sizes use decimal units with one decimal.

## Not verified

- The floor machine (M1 Air, 8 GB). Numbers above are from an M1 Pro.
- Linux. Core is platform-free except `Platform::current()`; the Linux name rules are tested by passing `Platform::Linux`.
- The scan and composition run on fixture names replicated in the tests, not on a generated tree, because core cannot depend on `xtask`.

# Milestone 07 evidence: CLI

## Setup

- Source: branch `task/m07-cli` on top of `03264b2`.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, APFS (case-insensitive). This is not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, debug build.
- Fixtures: correctness set from `xtask::fixtures::generate(Set::Correctness, tempdir)` in every test, demo set from `cargo xtask fixtures demo --out <dir>` for the sessions below. Preset fixtures in `crates/namechanger-cli/tests/fixtures/`: `photo-by-date.toml` is the first composition example of the rule model, `spaces.toml` replaces `_` and `-` by a space, so the `collision/` folder clashes.
- New dependencies for the CLI crate, all already in the workspace: jiff, regex, serde, serde_json. Dev: xtask, tempfile. No color or terminal crate: a 40 line ANSI helper in `src/out.rs`.

## Commands

```sh
cargo test -p namechanger-cli
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

## Results

| Criterion | Evidence | Result |
| --- | --- | --- |
| A preset file renames the demo tree like the core expectations | `preset_file_renames_the_fixture_like_the_contract_example`: `media/IMG_4821.JPG` becomes `2024-09-01 001.jpg`, shown in the dry run and then on disk | Pass |
| Without `--apply` nothing changes | `without_apply_nothing_on_disk_changes`: path and content snapshot of the whole correctness tree is equal before and after recursive dry runs with folders included, and no journal dir exists | Pass |
| `undo` after an app apply restores names | `undo_restores_names_after_a_cli_apply_and_an_app_apply`: a CLI apply, `history`, `undo`, `redo`, `undo`, then an apply made with `Journal::apply` directly (as the app does) in the same data dir, undone by the CLI. The tree equals the snapshot each time | Pass |
| Conflicts exit 1 and list every conflicting row | `conflicts_exit_1_and_list_every_conflicting_row`: both clashing rows listed with both reasons, dry run and `--apply` exit 1, tree untouched | Pass |
| `--json` parses | `json_prints_one_line_per_row_then_a_summary` | Pass |
| Recovery before applying | `an_interrupted_apply_needs_a_recover_choice`: a journal left by the `crash_after` hook makes `undo` exit 1 naming `--recover`, `--recover rollback` restores the tree | Pass, non-terminal path only |
| Exit 2 on usage errors, plain output when piped | `usage_errors_exit_2_and_plain_output_has_no_escapes` | Pass |

`cargo test -p namechanger-cli`: 9 passed. Clippy over the workspace with `-D warnings` and `fmt --check` are clean.

## Sample sessions

Demo set, `TZ=Europe/Vienna`, `NAMECHANGER_DATA_DIR` in a scratch dir, run from the set's root.

```text
$ namechanger presets import photo-by-date.toml
Imported "Photo by date" to <data dir>/presets/photo-by-date.toml
$ namechanger presets list
Photo by date  (photo-by-date.toml)

$ namechanger rename -p "photo by date" --kind image --sort modified Photos/Christmas
warning   Photos/Christmas/Screenshot 2024-12-24 at 18.03.22.jpg ->  001.jpg
          no EXIF taken, used the fallback
          the new name has leading whitespace
renamed   Photos/Christmas/IMG_5310.JPG -> 2024-12-24 002.jpg
renamed   Photos/Christmas/IMG_5311.JPG -> 2024-12-24 003.jpg
...
7 files: 7 to rename, 0 unchanged, 1 with warnings, 0 in conflict
Dry run, nothing changed. Add --apply to rename.

$ namechanger rename -p "photo by date" --kind image --sort modified --apply Photos/Christmas | tail -2
7 files: 7 to rename, 0 unchanged, 1 with warnings, 0 in conflict
Renamed 7 items. Undo with `namechanger undo`.

$ namechanger history
20261128-151212-564418  2026-11-28 16:12:12  apply                       7 items  complete  can undo
$ namechanger undo
Undone: 7 renames, entry 20261128-151212-597474.

$ namechanger scan-dates Scans
DD.MM.YYYY     3 files
YYYY-MM-DD     1 file
```

Conflicts, correctness set:

```text
$ namechanger rename -p spaces.toml correctness/collision; echo $?
conflict  .../collision/report-1.txt -> report 1.txt
          an entry with that name stays in the folder
          another file gets the same new name
conflict  .../collision/report_1.txt -> report 1.txt
          an entry with that name stays in the folder
          another file gets the same new name
3 files: 0 to rename, 1 unchanged, 0 with warnings, 2 in conflict
Fix the conflicts before applying.
1
```

JSON lines (`--json`): one object per row with `path`, `name`, `status`, `warnings`, `conflicts`, then `{"summary":{"files":..,"renamed":..,"unchanged":..,"warnings":..,"conflicts":..,"rule_errors":[],"applied":false,"journal":null}}`.

## Decisions

- A path that cannot be read fails the whole run before anything is composed, so a typo never renames a smaller batch.
- Unchanged rows are hidden in the text output unless `--all`; JSON always lists every row.
- A dry run exits 1 on conflicts too, so scripts can gate on it.
- `presets import` and `export` refuse to overwrite without `--force`.
- The date and time filters parse local dates (`2024-09-01`) or RFC 3339. `--taken-until` is exclusive, like core's `Taken` condition.
- Month names are English. The CLI does not pick the German locale from the environment.

## Not verified

- The interactive recovery prompt on a terminal (tests have no tty). The prompt reads one line from stdin and accepts `r`, `f` or `q`.
- Color output on a terminal beyond a manual look at one session; `NO_COLOR` is only checked through the piped-output test.
- Linux: the CLI has no platform code, but it was not built or run there.
- A preset saved by the running app: the app's preset writer does not exist yet, so the fixtures are hand-written to the preset format and loaded through `Preset::from_toml`. The journal is shared by construction (same `Journal::open(data_dir)`), covered by the test that applies through the library.
- Large batches: no timing run on the capacity set.

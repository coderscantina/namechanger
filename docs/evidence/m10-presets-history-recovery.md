# Milestone 10 evidence: presets, history and recovery

## Verdict

Presets, undo and redo of renames, the History sheet, the recovery prompt, filter chips, import options, Make unique and the double extension list work in the app on copies of the demo tree, each with its own data dir. Every acceptance line was run through the control socket and checked on disk.

Needs Mike:

- **The design rules are the agent's pick** ([design.md, Presets, history, filters and recovery](../design.md#presets-history-filters-and-recovery), marked Proposed). No variants were mocked up. The two calls worth a look: presets as a popover in the Rules header (a click applies and keeps it open, double-click or F2 renames), and History as a sheet rather than a panel.
- **A preset click applies it**, so the first click of a double-click (rename) applies that preset too. It is one undoable step; the alternative (click selects, Enter or a button applies) costs a second click on the common path.

## Setup

- Source: branch `task/m10-presets`, commits `b2bed3c` and `5f40f10` on top of `077d270`. Debug builds.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, external 2560x1440 display. Not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, `gpui-pre =0.3.14`, `gpui-component =0.11.0`. New app dependencies, both already workspace dependencies: `regex` (the name pattern chip) and `thiserror` (the preset store's errors).
- Fixture: `cargo xtask fixtures demo --out <scratch>` (digest `ff37837a…592678a`, 75 entries), copied to a fresh scratch folder for every run, with `NAMECHANGER_DATA_DIR` pointing at a scratch folder next to it.
- Driver: scratch Python scripts on the control socket (`dispatch`, `type`, `keys`, `mouse`, `state`, `resize`, `screenshot`). `state` now also reports the filter chips, the presets popover's rows, the activity line, the open sheet and the next undo and redo step.
- Target dir: this worktree built into its own `CARGO_TARGET_DIR` (`~/.cache/namechanger-target-m10`). With the shared one, cargo reused another worktree's `namechanger-core` artifacts (it hashes workspace members by their relative path) and the app failed to build against code that is not in this tree; see the new gotcha in `AGENTS.md`.

## Acceptance criteria

| Criterion | Result |
| --- | --- |
| A preset saved in the app applies identically from the CLI and back | Met. A preset imported with `namechanger presets import` (Date taken, `" "`, Number per folder, Original off, lowercase extension) shows up in the app's popover; applied there, the app's 65 new names equal `namechanger rename --preset "Photos by date" --recursive --json` on a second copy. Saved from the app as "From app" (`from-app.toml`), the CLI's names for it equal the app's. Then the app renamed its copy and the CLI ran `--preset <data dir>/presets/from-app.toml --apply` on the other: the two trees are identical (76 paths) |
| Quit after an apply, relaunch, undo: names and rules restored | Met. Apply "Photos by date" (65 files), quit, relaunch on the renamed folder: the undo stack is empty and the rules are the default; History lists "Renamed 65 files" with Undo. Clicking it puts back all 65 names (the tree equals the fixture), restores the rule list exactly (preset TOML equal), and History then shows "Put back 65 old names" with Redo and the apply as "Undone". `⌘Z` afterwards takes back the restored rules as a rule edit |
| A crash test leads to the recovery prompt and both choices work | Met. `NAMECHANGER_CRASH_AFTER=20` makes the apply exit the process (code 101) after 20 steps, 20 files renamed. The next launch shows the recovery sheet. Roll back: "Rolled back 20 renames", the tree equals the fixture. Finish (on a second crashed copy): "Finished 45 renames", the tree equals the CLI's full apply of the same preset. In both, every path the list shows exists |
| Filters change the batch and the Serializer numbering follows | Met. With Original name and a Number part on the whole demo tree (65 files, numbered 1 to 65), Kind Images leaves 34 numbered 1 to 34; adding the name pattern `^(IMG\|PXL)` leaves 25, size 480 B to 0.5 KB 24, date taken 2024-10-01 to 2024-10-02 18, each numbered from 1 in list order. The filtered-out rows stay in the folder entries (`Batch` passes every row to `Folder`, only shown rows to compose) |
| Screenshots of every new surface in dark and light, English and German | Met, at 1440x900 and 960x600, looked at; see below |

## What the milestone adds

- **Presets** (`⌘P` or "Presets" in the Rules header): a popover with a name field (Save, or Replace when the name exists), the saved presets, Import at the bottom. A click applies (one undoable step) and marks the preset with a check; double-click or F2 renames in place; the `⋯` menu duplicates ("Photos by date copy"), exports through a save panel, renames or deletes. A delete leaves "Deleted "name"" with Undo. The folder is read on every open, so CLI presets show up. The store (`src/presets/store.rs`) mirrors the CLI's `presets.rs` exactly (same slug, same `<data dir>/presets/<slug>.toml`); it was not moved into `namechanger-fs`, which another milestone was changing at the same time.
- **Undo and redo of renames**: `UndoEntry::Rename(journal id)` is pushed after every apply (also a stopped one). `⌘Z` on it runs `Journal::undo(Some(id))` in the background, restores the rules from the outcome's preset and moves the stack entry to redo as the undo's id; `⇧⌘Z` runs `Journal::redo` after checking that the newest redoable entry is the one on the stack. A step the journal refuses is dropped from the stack, so `⌘Z` moves on.
- **History** (`⌘Y`, clock button): day groups, time, what happened in words, the state when it needs attention, Undo or Redo where the journal allows. Undoing an older entry restores its rules as an undoable rule edit.
- **Recovery**: checked in the background at launch and inside every apply before the plan runs. The sheet resolves the interrupted entries oldest first; "Decide later" closes it, and the next Rename asks again.
- **Skipped steps** are reported in words in the Apply bar ("2 files skipped, first: IMG_4821.JPG is gone"), all of them in its tooltip.
- **The batch follows the disk**: after an apply by the planned moves, after undo, redo and recovery by looking each item up by `dev` and `ino` in its folder (shallow first). Renamed folders now carry the paths of the files inside them (before, a rename with "Add folders as rows" left stale paths).
- **After a Rename** the rules stay and the renamed names become the originals; the activity line says "Renamed 65 files. ⌘Z puts the old names back." and its tooltip explains the New name column.
- **Filters**: chips under the toolbar, see design.md. Kind and date taken read metadata in the background (cancelled by a newer change). While a new kind or date condition is read, the list shows no rows and Rename waits; the metadata stays cached, so changing it again is quick.
- **Import options** in a checked menu (Include subfolders, Include hidden files, Add folders as rows), saved in `settings.toml` under `[import]`; changing one imports the added paths again.
- **Make unique** appears in the Apply bar while conflicts include name clashes and adds the Whole name row (undoable).
- **Settings**: the double extension list (chips with `×`, a field that adds one on Enter, normalized to lowercase without the dot), saved as `double_extensions`; the chosen theme, language and accent now show as the strongest ink on the `chosen` tint with the others muted (they used `selected`, which is darker than the sheet in dark mode).
- All new strings in `en.toml` and `de.toml`.

## Screenshots

In `docs/evidence/m10/` (PNGs are gitignored; the scratch `shots.py` and `menus.py` on the control socket regenerate them), `<surface>-<dark|light>-<en|de>-<1440|960>.png`:

- `presets`: the popover with three presets, one applied. `presets-rename` (1440): renaming in place. `presets-deleted-dark-en-1440`: the delete notice with Undo.
- `applied`: after a Rename, the result line.
- `history`: an undo with Redo, the apply as Undone.
- `recovery`: the prompt after the crash test.
- `conflicts`: Make unique beside the conflict button. `unique`: after Make unique.
- `filters`: kind, size, pattern and date chips, the date chip with a typo in the danger tone.
- `settings`: the sheet with the double extensions.
- `menu-filter`, `menu-import`, `menu-preset` (1440): the toolbar's filter and import options menus and a preset's `⋯` menu.

Looked at and fixed during the run: the sheets let clicks through to the list (now they occlude), the chosen row and the settings' chosen options did not show in dark mode (new `chosen` token, AA-checked), the kind chip's menu sat outside the chip, a removed chip left the window without focus so shortcuts stopped, and the Apply bar lost "Renamed 65 files" as soon as the metadata of the new names was read. The German strings fit at 960 px.

## Checks

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass (the app crate: 53 tests); `cargo xtask locales` reports the same keys in en and de.
- New unit tests: `presets::store` (CLI slugs, save, rename, delete and restore, free names, import and export), `batch` (conditions compose with AND, metadata conditions show what passed, renamed folders carry their files, the rewrite of moved ancestors, clearing keeps the roots), `editor::history` (rename steps wait for the disk), `settings` (round trip with the new keys, double extension normalization), `filters` (sizes as the CLI reads them, day ranges include the last day), and the AA test covers the `chosen` token.

## Not verified

- Linux: not built or run. The new code has no platform branches; `batch::find_moves` uses `std::os::unix::fs::MetadataExt`, which Linux has.
- The open and save panels for preset import and export were not driven (they are modal); the store functions behind them are unit tested.
- The delete notice's Undo button and Duplicate were clicked once each by coordinates; Import was not.
- 10k-file timings with filters that read metadata, and `find_moves` on 10k items after an undo (one `lstat` per item plus a folder listing per moved item's folder, on the background executor).
- VoiceOver on the new popover, chips and sheets.

## Follow-ups

- **CLI**: it ignores the app's `double_extensions` setting, so a user who changes the list gets different names from the CLI for the same preset. The CLI could read `settings.toml` the same way.
- **fs**: `Entry` could carry how many steps are done, so the recovery sheet can say "40 of 65 renamed" instead of only the total. `Journal::redo` could take the id to redo, which would make the app's check unnecessary.
- **fs**: the shared preset store (slug, list, save) could move into `namechanger-fs` so the CLI and the app share one implementation; they are identical copies now.
- **Meta / fs**: the kind filter maps `FileField::Kind` (a UTI) to a kind; the concurrent change that makes the Kind part a readable name has to keep `namechanger_fs::filter` classifying by the UTI (or give it another field).
- The ⌘K palette's chosen row uses `selected`, which does not show on the overlay in dark mode; it could use `chosen` like the presets popover.
- The Apply bar keeps the last result ("Put back 65 old names") until the next action replaces it. A fade after a while would read calmer.

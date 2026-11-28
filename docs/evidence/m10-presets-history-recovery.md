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

## Library polish

Branch `task/polish-libs`, from `9c0eb1b`, commits `c90b539` to `3f35aab`. Apple M1 Pro 32 GB, macOS 27.2.1 (not the M1 Air floor machine), Rust 1.100.0, ffmpeg 9.1 from Homebrew. Own target dir `~/.cache/namechanger-target-libs`, since the app worktree changes the same crates.

What changed:

- **One preset store** in `namechanger_fs::presets` (list, read, save, rename, duplicate, delete and restore, import, export, `free_name`, `exists`, `path_of`, `slug`). The app's `presets/store.rs` moved there; the CLI's copy of slug, list and import is gone. `import(folder, file, replace)` refuses an existing name with `StoreError::Exists` unless `replace`; the app passes `true` as before, the CLI passes `--force`.
- **Naming settings** in `namechanger_fs::NamingSettings` (`double_extensions`), read from `<data dir>/settings.toml` with every other key ignored. The app flattens it into its `Settings` (`settings.naming.double_extensions`), so the file layout is unchanged. The CLI applies the list to the compose context, so a preset gives the same names in both; a settings file that does not parse is an error in the CLI.
- **Recovery progress**: `EntryState::Interrupted { done }`, the entry's items that had a rename run, worked out from where the files are now (the same scan `Journal::recover` uses, so it counts past the last written `done` line). The recovery sheet says "NameChanger stopped on {date} after renaming {done} of {count} files" (en and de, the plural strings; the one-file strings are unchanged), the CLI "apply <id> (65 items) was interrupted after 40 of 65 items". I counted items, not plan steps: a temp hop makes two steps of one file, and the sheet already speaks of files.
- **`Journal::redo(id, options)`**: with an id it redoes that undo while it is redoable, else `Error::NotRedoable`. The app's own history check in `workspace/reverse.rs` is gone; `NotRedoable` maps to the "history changed" message it showed before. That edit is outside my modules (two arms and the error mapping), made because the signature change touched the same lines anyway.
- **Metadata cache**: keyed by file identity alone, with the size and mtime the values were read at. An entry whose size or mtime no longer match is replaced on the next read instead of a second entry piling up beside it. `Meta::clear` empties it; the app calls it in `reimport` (one line in `workspace/mod.rs`). I picked clear over a size bound: a bound needs eviction for no case the app has, and between imports the cache holds one entry per file the user imported.
- **Smart Extract `version`**: a match that is a date the `date` pattern finds is skipped unless it starts with `v`. `09.01.2024`, `12.31.2024` and `01.02.24` are no versions; `v2024.09.01` and `1.31.2024` (no valid date) still are. `9.1.2024` is still a version, since Reformat Date does not read single-digit days either.
- **Movie dates**: `taken` for MP4 and MOV prefers `com.apple.quicktime.creationdate` from `moov/meta` (QuickTime layout, no version and flags) or `moov/udta/meta` (where ffmpeg writes it, with version and flags), read as `+0200`, `+02:00` or `Z`, then the `mvhd` time. Only `mvhd`, `meta` and `udta` boxes up to 1 MiB are read into memory; the rest are skipped by seeking as before.
- **Control socket**: `$TMPDIR/namechanger-<pid>.sock`, or `/tmp/namechanger-<uid>-<pid>.sock` when the first is 104 bytes or longer. The app now depends on `libc` (already in the tree) for `getuid`.

Commands and results:

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo test --workspace`: 186 passed, 1 ignored (the APFS image test). `cargo xtask locales`: same keys in en and de.
- New tests: `presets` (duplicate counts up, import refuses then replaces), `settings` in fs (the app's file shape, a bad value), the app's `settings` round trip read back by `NamingSettings::load`, `cli::the_double_extensions_of_the_app_settings_apply` (the binary gives `Show.nfo.TXT` by default and `Show.NFO.TXT` once the app's `settings.toml` lists `nfo.txt`, matching an in-process compose with the same settings), the CLI recovery message ("1 of 2 items"), `recovery` (the 10k crash reports as done exactly the items its first 12,345 plan steps touch), `apply` (redo by id, then `NotRedoable` for the same id), `fixtures::a_changed_file_replaces_its_cache_entry` and `clear` in the cache test, the version rows in `smart`, `exif::apple_meta_without_version_flags`, `exif::apple_dates_take_either_offset_form`, `fixtures::movie_dates_prefer_apples_creation_date_over_mvhd` (ffmpeg makes `.mov` and `.mp4` with and without the Apple key; skips with a note when ffmpeg is missing), `control::a_long_temp_dir_falls_back_to_tmp`.

Not verified:

- Linux: not built or run. Nothing here branches on the platform; `getuid` and the 104-byte check apply there too (Linux allows 108, so the fallback kicks in slightly early).
- A movie straight from an iPhone: the QuickTime `meta` layout is covered by a hand-built box, not a real camera file.
- The recovery sheet and the redo path were not driven in the running app; the strings and the journal calls behind them are tested.

## Polish pass

A fresh-eyes pass over the whole app before the 1.0 gate, on branch `task/polish-ui` on top of `9c0eb1b`. Debug builds for the screenshots, a release build for the timings. Same machine (Apple M1 Pro, 32 GB, macOS 27.2.1, not the M1 Air floor machine), Rust 1.100.0, `gpui-pre =0.3.14`, `gpui-component =0.11.0`, no new dependencies. Own target dir `~/.cache/namechanger-target-ui` (another worktree changed the same crates).

Fixture: `cargo xtask fixtures demo` (digest `ff37837a…592678a`, 75 entries), copied to a fresh scratch folder with its own `NAMECHANGER_DATA_DIR` for every run. Driver: scratch Python on the control socket. The tour per run: empty window, import, the `⌘K` search, a photo preset built by hand (Date taken with the token reference open, a space, Number, Original off, lowercase extension, saved as "Photos by date"), a music preset (Artist, " - ", Track, " ", Title, saved as "Music"), Reformat Date with its scan, Smart Extract picked from `Show.Name.S01E01`, the presets popover, the inspector, Rename, `⌘Z`, History, conflicts with the next one selected, Make unique, filter chips, settings. Plus Tab through every stop, the toolbar and row menus, the recovery sheet after a crash test.

Coverage: layout depends on language and width, color on theme, so the tour ran as dark English and light German, each at 1440x900 and 960x600: every language at every width, every theme at every width. Every shot was looked at. They are in `docs/evidence/polish/` as `<scene>-<theme>-<lang>-<width>.png`, plus `fix-*.png` and `recovery-*.png`.

### The six known issues

| Issue | Result |
| --- | --- |
| `⌘K` search: highlighted row invisible on dark popovers | Fixed: the chosen row and hover use `chosen`, like the presets popover (`palette-*`). The same flaw was in gpui-component's menus and every ghost button hover, which use its `accent` color, set to `selected`; that is `chosen` now (`fix-menu-highlight-dark-en-1440.png`). The token reference rows hovered with `hover`, also darker than the overlay; now `chosen` |
| Date token reference pops out past the Rules pane | Fixed: it opens right under the format field at the field's width, measured at paint (`tokens-*`). Where the window leaves less room below, its list scrolls instead of the card sliding up over the field (it covered the field at 960x600 before) |
| Truncated rule row summaries | Fixed: a summary cut off by the column shows in full in a tooltip; one that fits has none. Whether it fits is measured at paint (`fix-summary-tooltip-dark-en-1440.png`) |
| Opened editor at 960x600 off screen | Fixed: opening a row scrolls the list so the open row shows, whole if it fits, else from its top (`fix-reveal-dark-en-960.png`, `photo-number-*-960`, `smart-*-960`) |
| Typing latency on 10k files | No app fix needed, see below |
| Reduce motion while running | gpui has no notification for it (only `App::set_reduce_motion`). The app reads `accessibilityDisplayShouldReduceMotion` again whenever its window becomes active, which covers the real path: the switch is in System Settings, so the user comes back to the app after changing it. Not verified by flipping the system switch |

### Typing on 10k files

Release build, one demo JPEG copied to 10,000 names in one folder, a Text part, 14 keystrokes 300 ms apart, `NAMECHANGER_TIMING=1`. The timing line gained `frame_ms`, the keystroke's frame from render start to paint. `shown_ms` also holds the wait for the next display refresh (up to 16.7 ms at 60 Hz), so the work per keystroke is `compose_ms + frame_ms`.

The machine was never idle: other agents were compiling the whole time (load average 4 to 6). Two things moved the numbers more than any code: macOS runs a background app's main thread about twice as slow, and the scripts' host app took the foreground back within a second. With the app brought forward before every keystroke:

| Run | compose_ms median (max) | frame_ms median (max) | shown_ms median (max) |
| --- | --- | --- | --- |
| Frontmost, load 4.2 | 5.1 (12.4) | 3.3 (5.6) | 19.2 (20.9) |
| Frontmost, load 4.7 | 8.3 (11.8) | 4.4 (7.7) | 19.0 (20.3) |
| Background (for comparison), load 4.5 | 11.6 (14.8) | 4.8 (5.5) | 17.0 (26.0) |

Uncontended keystrokes (13 of 14 in the first run) take 5.0 ms to compose and 3.2 ms to draw: 8.3 ms of work, half a frame, and the new names are in the first frame after the keystroke. Under the parallel builds a keystroke reaches about 12 + 5 = 17 to 19 ms. Of the handler time, `Composer::preview` is all but 0.1 ms; the app's own share is the frame, 3 to 5 ms for the whole window. So on this machine a keystroke fits one frame when the CPU is free, and the cost that pushes it over under load is core's preview, out of scope here (the parallel compose follow-up from milestone 08 still applies).

### Found in the tour and fixed

- **Inspector stale after Rename**: the selected row kept showing the old name and path (`invoice (1).pdf` after it became `4.pdf`). The inspector now follows the batch whenever its rows change.
- **Apply bar result line went stale**: "Renamed 65 files. ⌘Z puts the old names back." stayed after the next rule edit, when `⌘Z` takes back the edit instead; "Put back 65 old names" stayed through applying other presets and Make unique. The line now belongs to the rules it was reported with and goes with the next rule edit; filters and sorting keep it.
- **Invisible focus on the file list**: Tab reached the list with no selected row and nothing showed. A list reached with no selection selects its first row, which shows the focus ring, and fills the inspector and the open editor's result line right after import.
- **Inspector dates wrapped**: "2024-09-01 / 14:50" broke over two lines because the hidden `+` kept its width beside every value. The `+` now lies over the value's end on hover, so values use the full width.
- **German status reasons truncated** in the 200 px status column: "Gleicher Name wie eine and…" is now "Name kommt doppelt vor", "Name im Ordner schon vergeben" "Name im Ordner vergeben", "Die Regeln enthalten einen Fehler" "Fehler in den Regeln".
- The control socket's `mouse` gained `hover` (a move with no button), so hover states and tooltips can be captured; `move` holds the button down and never showed them.

### Seen and left

- **Empty window**: the dashed border (`rule` on `surface`) is faint in dark mode, by the tokens. Left: it is the design's quiet drop target and the sentence and Open button carry it.
- **Inspector file name** breaks mid-word when it has no spaces ("Show.Name.S01E01.720p.WEB.m / kv"). Left: wrapping keeps the whole name readable; a break at dots would need a custom text element.
- **Smart Extract with a custom pattern** summarizes as the raw regex. Correct, but cryptic for a first-time user; "Smart extract, custom pattern" would read better. Left because it changes the summary wording design for every pattern row.
- **The floating inspector at 960 px** covers the Rename button until `⌘I` closes it. Left: it is the overlay the design asks for below 1180 px.
- **Settings accent row** wraps to two lines (four and two swatches) at the sheet's width. Left: nothing clips, and a wider sheet is a layout change.
- **The add field in Settings** (double extensions) is filled with `frame`, darker than the sheet in dark mode, as every input on an overlay is. It reads as a field; left with the shared input style.
- **The ⌘K highlight** with `chosen` is quiet in dark mode (one lightness step over `overlay`). It shows, as the token's AA rule allows; a stronger tint would need a new token.

### Checks

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (app crate: 53 tests) and `cargo xtask locales` (en and de have the same keys) pass.

### Not verified

- Tooltips were captured for the cut-off summary only; the others were read in code.
- Reduce motion: the re-read on activation was not exercised by switching the system setting.
- An idle machine for the timings, and the M1 Air floor machine.
- Linux: not built. The activation re-read calls `gsettings` there, a short process on the main thread each time the window becomes active.
- The open panel and Finder drops (modal or outside the app); import was driven through command-line paths, the same code.

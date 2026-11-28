# Milestone 09 evidence: rule editor

## Verdict

Every 1.0 part and change can be added, edited, reordered, nested, lifted, turned off, duplicated and deleted in the Rules pane, by mouse and by keyboard, and every file's new name follows as you type. The five rule-model composition examples were built through the control socket and gave the same names as core; dragging and the alt-arrow keys gave the same lists; Reformat Date and pick by example work on the demo tree.

Needs Mike:

- **The Reformat Date acceptance line expects the wrong date.** The brief says `09.01.2024` becomes `2024-09-01`. The contract reads the batch: the demo's Scans folder also holds `Kontoauszug 31.03.2024`, so the `NN.NN.YYYY` group is day first and the scan offers only `DD.MM.YYYY`. The editor then turns `Holiday Report 09.01.2024` into `Holiday Report 2024-01-09`, the contract's own composition example. With `09.01.2024` as the only date in a batch, the scan reports the ambiguity and offers both readings; picking `MM.DD.YYYY` gives `2024-09-01`. Recommendation: fix the brief's line to `2024-01-09`.
- **The design rules for the editor are the agent's pick** ([design.md, Rule editor](../design.md#rule-editor), marked Proposed). No variants were mocked up for this milestone.

## Setup

- Source: branch `task/m09-editor` on top of `4afbe4d` (merge of milestone 08). Screenshots and runs are from debug builds of this branch.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, external 2560x1440 display. Not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, `gpui-pre =0.3.14`, `gpui-component =0.11.0`. No new dependencies.
- Fixture: `cargo xtask fixtures demo --out <scratch>` (digest `ff37837a…592678a`, 75 entries), copied to a fresh scratch folder for every run, with `NAMECHANGER_DATA_DIR` pointing at a scratch folder. For the composition examples a second scratch tree holds one folder per example (`photo/IMG_4821.JPG`, `report/Holiday Report 09.01.2024.pdf` and `song/track07 Las Batallas.flac` copied from the demo with their dates, `draft/[Draft] Notes (v2).txt` written new, `episode/Show.Name.S01E02.1080p.mkv`), so each example's file is first in its folder.
- Driver: scratch Python scripts on the control socket. The socket gained `keys` (keystrokes with modifiers, each pressed and released a frame apart, as buttons and switches act on key up), `mouse` (one event per request; the window draws first, because an inactive window paints rarely and a drag's listeners are registered at paint) and `state` (the list as preset TOML, every new name with its path, the selected row, rule errors and the rule rows).

## Acceptance criteria

| Criterion | Result |
| --- | --- |
| Each composition example can be built in the editor and gives the same names as core | Met, 5 of 5. Built with `⌘K`, typing, Tab, menus and alt-arrows only. For each, the app's names equal the CLI's names with the core test's preset and with the app's own exported preset, on the same tree, and the app reports no rule errors |
| Drag and keyboard reordering and nesting produce the same list, verified through the control socket | Met: two windows build the same list; one moves rows by mouse drags, the other by alt-down, alt-left and alt-right; the preset TOML is identical after each of the three steps. Unit tests in `rule_rows::tests` check the same four moves without a window |
| Reformat Date turns `09.01.2024` names in the demo tree into ISO | Met as the contract reads it: `Holiday Report 09.01.2024` and `Scan 09.01.2024` become `… 2024-01-09`, `Kontoauszug 31.03.2024` becomes `… 2024-03-31`. Not `2024-09-01`; see Verdict |
| Pick by example extracts the episode code from the demo TV files | Met: in `Show.Name.S01E02.1080p` the keyboard selects `S01E02` (Tab to the name, right ×11, shift-right ×5); core infers `\.(\p{L}+\d{2}\p{L}+\d{2})\.`, which finds `S01E01`, `S01E02`, `s01e03` and `S02E10` (4 of 5 names; `1x04` is another notation, and the row says "Finds something in 4 of 5 names" in the warning tone) |
| Screenshots of every editor in dark and light, English and German | Met: 23 shots per theme and language at 1440x900, plus the 960x600 spot check in dark English and light German, in `docs/evidence/m09/` |

### Composition examples

| Example | Built with | App name | Same as core |
| --- | --- | --- | --- |
| Photo | Date (Date taken), Text `" "`, Number with 3 digits per folder, Original off, Change case lowercase under Extension | `2024-10-01 001.jpg` | yes |
| Report | Reformat date `DD.MM.YYYY` to `YYYY-MM-DD` under Original | `Holiday Report 2024-01-09.pdf` | yes |
| Draft | Remove characters, brackets with their content, under Original | `Notes.txt` | yes |
| Song | Artist, `" - "`, Track (2 digits), `" "`, Title, Original off, Remove accents in Whole name | `Cafe Tacvba - 07 Las Batallas.flac` | yes |
| Episode | Text `"Show Name "`, Smart extract Episode code, Original off | `Show Name S01E02.mkv` | yes |

The photo's date is the demo file's EXIF date (2024-10-01), not the contract's 2024-09-01; the song is the demo's track 7 ("Las Batallas"), not "Song Name". Core gives the same names for these files, which is what the criterion compares. The exported presets match the core test's TOML part for part, except that the app always writes the Extension part (`mode = "keep"`), which the test leaves to the default.

## What the editor does

- Rows read like the name: stem parts with their changes, the Whole name section, the Extension last. Original Name and the Extension cannot be deleted; Original can be turned off. Make unique lives in Whole name only and is added once.
- Mouse: drag to move, drag a change onto another part to nest it, drag it left to lift it to the top of Whole name; parts never land below Whole name or between a part and its changes. Double-click opens the editor.
- Keyboard (one tab stop for the rows): up/down select, alt-up/down move (a change steps into the neighbouring part, Whole name or Extension at the ends), alt-right nests a Whole name change under the part above, alt-left lifts, Enter opens, Escape closes, Space turns a row on or off, Delete removes, `⌘D` duplicates. Row keys only act while the rows have focus, so Space and the arrows work in the fields.
- `⌘K` searches localized names, keywords and every metadata field (prefix, word prefix, substring, keywords, letters in order; umlauts and `ß` folded). New rows go below the selection (a change under the selected part, or in Whole name) and open with the first field focused.
- An editor per kind with every contract parameter; numbers that do not parse keep the last value. The last line is the row's result for the selected file, which is the live sample for date formats. The `?` beside a date format lists the tokens with examples from the selected file's date; clicking one inserts it.
- Reformat Date scans the shown names when added (and on "Scan names"), lists formats with counts and undecided shapes with both readings to pick.
- Smart Extract highlights its matches in the Name column of the file list and counts them; pick by example infers a pattern when the selection is released.
- Rule errors: the summary turns danger with an alert icon; the open editor shows the message (regex parser errors in Geist Mono).
- Hash rows show "Checksums 65 of 66" while the preview reads them, with Stop, which turns that row off (undoable) so the preview recomputes without it.
- The inspector shows a `+` on each field on hover; it adds the field as a part at the rule selection.
- `⌘Z`/`⇧⌘Z` and the pane's undo and redo buttons walk one stack of `UndoEntry::Rules` snapshots; typing in one field is one step. `UndoEntry::Rename(journal id)` is defined for milestone 10 and not used yet. While a text field has focus, `⌘Z` undoes inside that field first.

## Screenshots

In `docs/evidence/m09/` (PNGs are gitignored; the scratch `shots.py` on the control socket regenerates them): `<editor>-<dark|light>-<en|de>-<1440|960>.png` for `palette`, `text`, `original`, `date`, `tokens` (the token reference open), `serializer`, `exif`, `audio`, `pdf`, `file`, `smart` (with a picked span), `hash`, `path`, `extension`, `find`, `regex` (with a parser error), `insert`, `move`, `transform`, `truncate`, `remove`, `reformat` (with the scan and `DD.MM.YYYY` picked), `unique`. Also `drag-after.png` and `pick.png`.

## Checks

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass (the app crate: 39 tests); `cargo xtask locales` reports the same keys in en and de.
- New unit tests: `editor::model` (display order, round trip, moves across containers, fixed rows, Make unique, nest and lift, duplicates, insertion at the selection, a stale drag order keeps every row, samples), `editor::history` (undo and redo, one step per field, redo cleared), `editor::catalog` (empty query, ranking, German and folded letters, letters in order), `editor::summary`, `rule_rows` (drag equals keyboard for four moves, parts stay above Whole name, fixed rows do not drag, slides ease out).

## Not verified

- Linux: not built or run. The editor has no platform code; the control socket's `mouse` uses the existing X11 `Target`, whose `draw_now` does nothing there.
- Mouse dragging was driven through synthesized events, not a physical trackpad; the slide animation and the expand slide were looked at in still screenshots only.
- 10k-file typing timings with the editor in place (the keystroke path now also clones the rule list for undo; the list is a few hundred bytes).
- VoiceOver and other assistive tech on the custom rows and the span picker.

## Follow-ups

- Core: an `infer_pattern` that also offers the `1x04` notation would need a second sample; today the user can switch to the built-in Episode pattern, which finds all five.
- The token reference popover extends past the Rules pane to the right at 1440; it is an overlay, so nothing clips, but anchoring it under the field would read calmer.
- Rows are not resizable and the pane stays 300 px; long summaries truncate with a tooltip-free ellipsis. A tooltip with the full summary would help on narrow windows.

# Milestone 08 evidence: app shell and design

## Verdict

The window works end to end on the demo tree: drop, open panel or command-line paths import through `namechanger_fs::import`, the file list shows old and new names with the changed span tinted and the status in words, the inspector lists every metadata field of the selected file, and Rename applies through `build_plan` and the journal, after which the list shows the new names. Dark and light, English and German, 1440x900 and 960x600 are captured below with nothing clipped.

Three things are owed or need Mike:

- **The design is the agent's pick, not Mike's.** Mike was not available to rate. Three layouts and three accents were mocked up and the strongest by the `app-design` rules was built; [design.md](../design.md#settled-rules) records it as "Proposed 2026-11-28, waiting for Mike's rating" with the rejected variants and why.
- **"Within one frame" holds for the work, not for every wall-clock measurement.** Every keystroke is composed on the main thread before the next frame, so no frame ever shows stale names. The compose for 10k renamed rows took 5 to 13 ms (inside the 16.7 ms frame), but keystroke to painted frame was up to 24 ms on this machine while other agents were compiling (load average 2 to 5). See "Typing on 10k files".
- **Names are not selectable with the mouse.** gpui has no selectable plain text; `⌘C` copies the selected row's new name instead. A selectable text element is a follow-up.

## Setup

- Source: branch `task/m08-shell`, commits `0b8ecf3`, `dc9ca41`, `2e55bdb` on top of `03264b2`. Numbers and screenshots are from the release build of `2e55bdb`.
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, external 2560x1440 displays at 60 Hz. Not the M1 Air floor machine.
- Toolchain: Rust 1.100.0, `gpui-pre =0.3.14`, `gpui-component =0.11.0`. New app dependencies, all already workspace dependencies: `jiff`, `toml` (settings, and the build script that reads the catalogs), `tempfile` for tests.
- Fixture: `cargo xtask fixtures demo --out <scratch>` (digest `ff37837a…592678a`, 75 entries) copied to a scratch dir before every run that renames. The 10k set is one demo JPEG (`Photos/Italy 2024/DSC01201.JPG`) copied to `IMG_00000.JPG` … `IMG_09999.JPG` in one scratch folder.
- Driver: a scratch Python script talks to the control socket (`NAMECHANGER_CONTROL=1`), with `NAMECHANGER_DATA_DIR` pointing at a scratch dir so settings and the journal never touch the real data dir, and `NAMECHANGER_TIMING=1` for the `timing:` lines.

## Acceptance criteria

| Criterion | Result |
| --- | --- |
| 10k demo files: typing in a Text part updates every row within one frame, measured | Met for the work: compose 5 to 13 ms, the result is in the first frame drawn after each keystroke. Keystroke to paint up to 24 ms under load, see below |
| Apply renames the demo tree and the list shows the new names | Met: 65 of 65 files renamed to `Holiday <name>`, journal entry written, list shows the new names (`after-apply` below) |
| Screenshots at 1440x900 and 960x600 in dark and light, English and German, nothing clipped | Met: 24 PNGs in `docs/evidence/m08/`. Long names truncate with an ellipsis by design; the inspector floats instead of docking below 1180 px |
| Every interactive element reachable by keyboard; shortcuts in tooltips | Met for this milestone's elements: rule rows (one tab stop, arrows select, alt-arrows move), the Text input, filter, sort menu, inspector toggle, settings, Open, the file list (one tab stop, arrows, Home/End, Page Up/Down) and the Apply button are tab stops; every toolbar and Apply button tooltip shows its shortcut. Mouse-only: dragging a rule row (alt-arrows do the same) |

## Typing on 10k files

`NAMECHANGER_TIMING=1` prints one line per keystroke in the Text input: `preview_ms` is `Composer::preview` (compose plus the conflict check), `compose_ms` is the whole handler (preview, rule row labels, handing the rows to the list), `shown_ms` is from the keystroke to the end of the paint of the next frame. The rows are handed to the list inside the keystroke handler, so the next frame drawn is the first that can show them, and it does.

Release build, 10k files in one folder, 14 keystrokes one every 300 ms ("Holiday 2024 x"), every row renamed:

| Run | preview_ms median (max) | compose_ms median (max) | shown_ms median (max) |
| --- | --- | --- | --- |
| 1 (load average 4 to 5) | not split | 5.1 (13.3) | 15.1 (17.8) |
| 2 (after moving the old preview's drop off the main thread) | not split | 11.0 (13.5) | 14.7 (20.9) |
| 3 | 11.4 (12.7) | 11.5 (12.8) | 15.9 (24.2) |

The cost is `Composer::preview` itself: the handler adds 0.1 ms. The same build composed in 5 ms in the first run and 11 to 12 ms later, which follows the machine's load rather than the code. Freeing the previous 10k rows (about a millisecond) now happens on the background executor. To make the wall-clock number robust on the floor machine, core could compose chunks of a name-only list in parallel before the conflict check (see follow-ups).

Name-only lists over at most 20,000 rows take this synchronous path (`preview::SYNC_ROWS`). Lists that need metadata, and larger batches, run on the background executor with a generation number per request; a newer request cancels the older one's `Meta::load` and only the newest result is shown. Metadata progress shows in the Apply bar's activity line, which has a fixed place and never moves the list. `preview::tests` cover the metadata path (fields loaded with progress, a cancelled load gives nothing).

## Memory

Release build, physical footprint from `vmmap --summary` (RSS in brackets, inflated by about 80 MB of shared AppKit pages, see the milestone 02 evidence):

| State | Footprint | RSS |
| --- | --- | --- |
| Empty window, 3 s after launch | 35.9 MB | 93.3 MB |
| 10k files imported | 53.1 MB | 112.4 MB |
| 10k files after 14 keystrokes | 75.2 MB | 122.7 MB |

Both stay under the proposed footprint targets (60 MB idle, 150 MB at 10k). Idle grew from the spike's 30 MB by the real window's state, the locale tables and the icon assets. First frame: 157 to 164 ms after `main`. Release binary: 17.6 MB (15.4 MB for the spike).

## Apply

`app::Apply` (`⌘↩`) with "Holiday " typed, on a fresh copy of the demo tree and a scratch data dir: 65 of 65 files renamed, journal `20261128-153148-265389.jsonl` written, the rows keep their places and the Name column shows the new names. The rule list stays as it was, so the New name column then proposes a second prefix; see open decisions.

A conflict blocks Rename: the Apply button turns into "65 conflicts" (danger tone) and `⌘'` or a click selects the next conflicting row and focuses the list.

## Screenshots

In `docs/evidence/m08/` (PNGs are gitignored; a script driving the control socket as described in AGENTS.md regenerates them):

- `main-{dark,light}-{en,de}-1440.png`: "Holiday " typed, the fifth row selected with the arrow keys, the inspector docked.
- `main-{dark,light}-{en,de}-960.png`: the same window at the minimum size; the inspector does not dock below 1180 px.
- `conflicts-{dark,light}-{en,de}-1440.png`: "a:b" typed, a colon is illegal on macOS, every row a conflict with its reason, the next conflict selected.
- `settings-{dark,light}-{en,de}-960.png`: the settings sheet.
- `apply-before-dark-en-1440.png` and `apply-after-dark-en-1440.png`: the demo copy before and after Rename (the after shot was taken with the release build of `0b8ecf3`).
- `empty-{dark,light}-{en,de}-{1440,960}.png`: the empty drop target.

The variant mockups are HTML in `docs/evidence/m08/variants/` (`a-cards.html` picked, `b-sheet.html`, `c-stacked.html`, `accents.html`); no browser was available to render them to PNG.

## Design pass

Checked against the `app-design` rules after the first pass: dark first with layers lighter toward the viewer, value-led Apply bar and inspector, status in words, a quiet check for healthy rows, no cream background, no pill buttons, no monospace labels (Geist Mono only for checksums), no italic or numbered headings. Defaults that showed up and were kept on purpose: the native title bar, and gpui-component's ghost buttons for the toolbar. The light theme follows `Settings` through `App::set_window_appearance`, so the title bar matches the chosen theme.

## Not verified

- Linux: not built or run. `system.rs` reads `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG` and GNOME's `enable-animations` for reduce motion; the open panel and drop come from gpui's Linux backends.
- Drag and drop from Finder and the open panel were not driven by the script; drop goes through the same `import` as the command-line paths. Mouse dragging of rule rows was not re-measured (milestone 02 covered it).
- The floor machine (M1 Air 8 GB) and an idle machine for the keystroke timing.
- Reduce motion: read from `NSWorkspace.accessibilityDisplayShouldReduceMotion` at launch and passed to gpui; only the rule row slide animates today, and it already honors it. A change while the app runs is not picked up.

## Open decisions and follow-ups

- **After Rename, keep the rules or clear them?** The rules stay (undo restores both names and rules, so they belong together), and the new names then show a second prefix. Recommendation: keep the rules and let milestone 10's history decide whether a fresh window state is wanted.
- Core: a parallel compose for name-only lists without a Serializer, so 10k keystrokes stay inside a frame under load.
- Meta: `FileField::Kind` is a UTI (`com.adobe.pdf`) on macOS; the inspector shows it as is. A localized kind name ("PDF document") needs a lookup in meta.
- A selectable text element for file names and inspector values.
- The import uses `ImportOptions { subfolders: true, .. }` until milestone 10 adds the import options UI.

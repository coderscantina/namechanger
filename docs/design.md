# Design

Owned by App. The visual and interaction rules for NameChanger. Mike's `app-design` skill fills gaps this file leaves open; a rule written here wins.

## Defaults

- **Theme:** dark and light, following the system appearance, with a manual override in settings. Design and review dark first, then check light for real. README and marketing screenshots are dark.
- **Accent:** NameChanger's own, chosen with `design-variants` in milestone 08 and recorded below. The user picks from accent presets; each preset's label color is set by contrast and meets WCAG AA in both modes.
- **Tokens:** Shot Studio's role names (`frame`, `surface`, `raised`, `overlay`, `selected`, `hover`, `hairline`, `rule`, `text`, `muted`, `faint`, `accent`, `on-accent` for the label on the accent, `warning`, `danger`). A healthy row is quiet, so there is no success color. Sizes, radii and row heights are tokens. Layering by lightness: frame, list, card, popover.
- **Type:** Geist at a 15px base, Geist Mono only for regex patterns and the inferred Smart Extract pattern. File names are proportional. Tabular figures for counts, sizes and serial numbers.
- **Components:** gpui-component, restyled with the tokens. The rule row, the file list and the diff highlight are custom gpui elements on the same tokens.
- **Icons:** Hugeicons free, stroke 1.5px rounded, 18px in buttons, 14px inline (as in Shot Studio).
- **Window:** minimum 960x600, default 1280x800. Screenshot evidence at 1440x900 in dark and light, plus the minimum size to check nothing clips.
- **Motion:** views fade in over 90ms, hover feedback 100ms, a dragged row's neighbours slide over 120ms. Nothing moves when the preview recomputes. Respect reduced motion.

## Layout

One window, two columns: the rule list on the left (fixed width token, resizable), the file list on the right, the inspector as a collapsible right panel. The Apply button lives at the bottom of the file list and states what it does: "Rename 1,204 files". When conflicts exist it reads "3 conflicts" and the conflicting rows are one keystroke away.

## Interaction

- Keyboard first. Every action has a shortcut shown in its tooltip. `⌘↩` applies, `⌘Z` and `⇧⌘Z` undo and redo across names and rules, `⌘K` adds a rule by search, `⌘F` filters the file list, Delete removes the selected row, Esc closes the topmost popover first.
- The file list is one tab stop with arrow keys inside, virtualized, with old and new name in one row and the changed span tinted with the accent.
- Rule rows: drag to reorder, drag a change onto a part to nest it, drag it left to lift it to Whole name. Double-click a row or press Enter to edit; Enter in a field or Escape closes the editor. Edits apply as you type and sit on the undo stack, so Escape keeps them and `⌘Z` takes them back (see the rule editor rules below).
- Healthy is quiet. Unchanged rows are faint, renamed rows normal, warnings and conflicts carry a tone and a reason in words.
- `select-none` on chrome; file names, patterns and metadata values are selectable.
- An empty window is one drop target with a single sentence and an Open button.

## Settled rules

The `design-variants` skill adds each rule here with its date and the rejected variants with the reason each lost. Mike could not rate the milestone 08 variants in that run, so the agent picked by the `app-design` rules; the mockups are in [`evidence/m08/variants/`](evidence/m08/variants/).

### Main window: three cards on the frame

Proposed 2026-11-28, waiting for Mike's rating.

- The rule list (300 px), the file list (fills the rest) and the inspector (300 px) are three cards on the frame with an 8 px gutter. Each card has the same 44 px header with a hairline under it.
- The file list card holds a toolbar (filter field, sort menu, inspector toggle, settings, Open), the column header (Name, New name, Status, with a stronger rule under it), the rows, and the Apply bar at its bottom. The Apply bar leads with the file count in the strongest ink, then a quiet activity line ("Reading metadata 120 of 1,204"), then the Apply button on the right. Progress never moves anything else.
- Below 1180 px window width the inspector stops docking and floats over the list as an overlay card with a shadow when toggled (`⌘I`), so the list keeps room for two name columns at 960 px.
- Rows are 32 px at the 15 px body size. Old name muted, new name in the strongest ink with the changed span on a 24 % accent tint. Unchanged rows use the faint ink in both columns. A renamed row shows a muted check; a warning or conflict shows an alert icon and its reason in words in the warning or danger tone. The status column is 200 px; longer reasons truncate and show in full in a tooltip.
- The selected row is a gray tint (`selected`) with the text kept strongest; while the list has keyboard focus it also gets a 1 px accent ring. Tabbing into a list with no selection selects its first row, so the focus always shows.
- The empty window is one dashed drop target on the surface with a folder icon, one sentence and the primary Open button. Dropping anywhere on the window imports, and a drag over the window shows a 2 px accent ring and the accent tint.
- Inspector fields: label left in muted 13 px on a 112 px column, value right in the strongest ink; checksums put the value under the label in Geist Mono at 13 px. The field's `+` lies over the end of the value on hover, so values keep the full width and a date with its time stays on one line. The file group and checksums always show, the photo, audio and PDF groups only when the file carries one of their fields. Labels show at once with a faint `…` until the value is read.
- Settings is a sheet over a 45 % black scrim: Appearance, Language and Accent as rows of ghost buttons where the chosen one is the strongest ink on the `chosen` gray tint and the others are muted, then Double extensions as removable chips with a field that adds one on Enter.

Rejected:

- **One sheet split by hairlines** (`b-sheet.html`): the toolbar and the Apply bar span the whole window, so the Apply button sits under the inspector, far from the rows it acts on, and the panes lose the card layering the design asks for.
- **Two-line rows with a floating Apply bar** (`c-stacked.html`): old above new halves the rows per screen and turns the old-to-new comparison into a vertical eye jump; the floating bar covers the last rows.

### Accent: Lagoon

Proposed 2026-11-28, waiting for Mike's rating.

- NameChanger's accent is Lagoon, a saturated cyan: `#22c8e0` in dark, `#12b5cc` in light, with a near-black label `#061316`. It is the default preset.
- The user picks from six presets in settings: Lagoon, Iris, Flamingo, Lime, Tangerine, Cobalt. Each has a fill per mode and one label color chosen by contrast (white on Iris, Tangerine and Cobalt, near-black on the bright ones). Tangerine is a deeper orange (`#c44005`) so white text holds AA on it.
- Every text and surface pair, the label on every fill and the strongest ink on the changed-span tint meet WCAG AA in both modes; `theme::tests` computes the ratios from the tokens.

Rejected:

- **Iris** (violet, `accents.html`): reads as the stock AI-tool accent, and its changed-span tint is the dimmest of the three on the dark surface.
- **Flamingo** (pink): close enough to the conflict red that a tinted changed span looks like an error at a glance.

### Tokens

Proposed 2026-11-28, waiting for Mike's rating. Values live in `crates/namechanger-app/src/theme.rs`.

| Role | Dark | Light |
| --- | --- | --- |
| `frame` | `#0c0d10` | `#e6e8ec` |
| `surface` | `#131519` | `#f5f6f8` |
| `raised` | `#1b1e23` | `#ffffff` |
| `overlay` | `#252a31` | `#ffffff` with a shadow |
| `selected` | `#23272e` | `#e3e6eb` |
| `hairline` / `rule` | `#22252b` / `#30343b` | `#e2e4e8` / `#cfd2d8` |
| `text` / `muted` / `faint` | `#eceef2` / `#a3a9b4` / `#8f95a0` | `#15171b` / `#4d535c` / `#5d636d` |
| `warning` / `danger` | `#f0b43c` / `#ff6b66` | `#8a5a00` / `#c0262a` |

`faint` has to stay AA on every surface, so in light mode it sits close to `muted`; unchanged rows read quieter mainly because their new name drops from `text` to `faint`. Sizes: radius 8, body 15, small 13, file row 32, header 44, Apply bar 56, rule row 40.

### Rule editor

Proposed 2026-11-28 in milestone 09, waiting for Mike's rating. No variants were mocked up; these follow the main window rules above and the `app-design` skill.

- **Order.** Stem parts top to bottom, then the Whole name section, then the Extension part with its changes, always last. Whole name sits above the Extension because its changes act on the stem only, so the list still reads left to right as the name does.
- **Rows.** A 36 px card per row on the 40 px pitch, changes indented 24 px under their part. Left: a quiet 16 px on/off box (hairline border, a check in the strongest ink when on; empty when off, and the summary goes faint and struck through). Then the one-line summary ("Date taken, YYYY-MM-DD", quoted text for Text parts so spaces show), parts in the strongest ink, changes muted. Right: the `⋯` menu (Edit, Duplicate, Nest or Move to Whole name, Delete). There is no grip icon: the whole row is the handle (grab cursor), which leaves the summary room in the 300 px column. A summary cut off by the column shows in full in a tooltip; one that fits has none. The Whole name header is a quiet 13 px label row, not a card.
- **Errors.** A row that cannot run shows its summary in the danger tone with an alert icon whose tooltip has the message; the open editor shows the message in an 8 % danger tint box with a 30 % hairline, regex parser errors in Geist Mono. "No part makes text" shows as the same box above the rows.
- **Open editor.** It opens inside the row's card under a hairline, with labels above fields and one field per line. A change's editor starts with its kind name as a 13 px heading; a part's summary already names it. Choices are outline buttons with a caret opening a checked menu. The last line is the result of this row for the selected file ("Result for IMG_4821.JPG" over "2024-10-01"), over a hairline. Opening a row slides the rows below down and scrolls the list so the open row shows, whole if it fits, else from its top; dragging closes it first. The `?` beside a date format opens the token reference right under the field, at the field's width; its list scrolls when the window leaves less room below.
- **Fonts.** Date formats are proportional; Geist Mono only for regular expressions (Regular Expression, Move by pattern, a custom Smart Extract pattern), as the defaults say.
- **Add rule (`⌘K`).** A floating card (overlay, shadow) at the top of the Rules pane: a search field and up to eight results, one line each, the name left and a one-word meta right (Part, Change, or the field's group: Photo, Audio). New rows go below the selection and open at once.
- **Reformat Date.** The formats found in the shown names are small outline buttons with the file count; a picked one is the gray tint with a check. An undecided day-first or month-first shape shows its count in the warning tone and the two readings to pick from.
- **Pick by example.** The selected file's stem as a row of character cells on the surface with a rule border (accent when focused). The selection is the accent tint; drag or shift-arrows select, and the pattern is inferred on release.
- **Inspector.** Each field row shows a `+` on hover that adds the field as a part at the rule selection.


### Presets, history, filters and recovery

Proposed 2026-11-28 in milestone 10, waiting for Mike's rating. No variants were mocked up; these follow the rules above and the `app-design` skill.

- **Presets live in the Rules card header**, as a quiet "Presets" button with a caret left of undo and redo (`⌘P`). It opens a floating card over the rule rows, like the add-rule search: a name field with Save (Replace when the name exists) on top, the presets one line each, an Import button at the bottom. A click applies a preset and marks it with a check; the popover stays open so presets can be compared. Double-click or F2 renames in place (Enter or leaving the field confirms, Escape cancels). Each row's `⋯` menu has Rename, Duplicate, Export and Delete. Delete has no confirm dialog: the popover shows "Deleted "name"" with Undo until it closes. Up and down choose, Enter applies. The folder is read again whenever the popover opens, so presets saved by the CLI show up.
- **The chosen row in a popover** uses the `chosen` token (`#292e36` dark, `#e3e6eb` light), one step lighter than `overlay` in dark mode and as light as `faint` text allows at AA, because `selected` and `hover` are darker than the overlay there and do not show. The settings sheet's chosen options, the `⌘K` search, the date token reference and gpui-component's menus (its `accent` color) use it too, for the chosen row and for hover.
- **After a Rename the rules stay.** The list shows the new names as the originals, and the Apply bar says "Renamed 65 files. ⌘Z puts the old names back."; its tooltip explains that the New name column now shows what another Rename would do. The line goes with the next rule edit, because `⌘Z` then takes back the edit; filters and sorting keep it. `⌘Z` undoes the rename on disk and restores the rules it was made with, `⇧⌘Z` redoes it.
- **History is a sheet** (toolbar clock button, `⌘Y`): applies, undos and redos newest first under day-group rows (Today, Yesterday, a date), one 40 px row each with the time, what happened in words, the state only when it needs attention (Stopped in the warning tone, Interrupted in the danger tone, a quiet "Undone"), and an Undo or Redo button where the journal allows one.
- **Recovery is a calm sheet at launch** with no close button: what was interrupted, when and how many files, then the two choices in one sentence each. Roll back is the primary button, Finish the secondary, "Decide later" a ghost button on the left. Another apply asks again first.
- **Filters are chips** in a row under the file list toolbar that shows only while a filter is set: a funnel icon, one chip per condition with its fields inline (Kind with a caret menu of kinds, Size from and to, Name pattern in Geist Mono, Date taken from and to, both days included), each with an `×`, and "Clear all". A field that does not parse turns its chip's border to the danger tone. The toolbar's funnel button opens the menu that adds them and shows the selected tint while any filter is set. The `⌘F` name field stays in the toolbar and gained a clear button.
- **Import options** are a checked menu on a folder button left of Open: Include subfolders (on by default), Include hidden files, Add folders as rows. Changing one imports the added paths again. They are saved in the settings.
- **Make unique** is a secondary button left of the conflict button in the Apply bar, shown only while some conflicts are name clashes.
- **Skipped files** after an undo, redo or recovery are reported in the Apply bar's activity line in the warning tone ("2 files skipped, first: IMG_4821.JPG is gone"), with every one in its tooltip.

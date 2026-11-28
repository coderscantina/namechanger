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
- Rule rows: drag to reorder, drag right onto a part to nest a change, drag left to lift it to Whole name. Double-click a row to edit, Enter confirms, Escape cancels.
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
- The selected row is a gray tint (`selected`) with the text kept strongest; while the list has keyboard focus it also gets a 1 px accent ring.
- The empty window is one dashed drop target on the surface with a folder icon, one sentence and the primary Open button. Dropping anywhere on the window imports, and a drag over the window shows a 2 px accent ring and the accent tint.
- Inspector fields: label left in muted 13 px on a 112 px column, value right in the strongest ink; checksums put the value under the label in Geist Mono at 13 px. The file group and checksums always show, the photo, audio and PDF groups only when the file carries one of their fields. Labels show at once with a faint `…` until the value is read.
- Settings is a sheet over a 45 % black scrim: Appearance, Language and Accent as rows of ghost buttons where the chosen one is the gray tint.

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

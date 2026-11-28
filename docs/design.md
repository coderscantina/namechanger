# Design

Owned by App. The visual and interaction rules for NameChanger. Mike's `app-design` skill fills gaps this file leaves open; a rule written here wins.

## Defaults

- **Theme:** dark and light, following the system appearance, with a manual override in settings. Design and review dark first, then check light for real. README and marketing screenshots are dark.
- **Accent:** NameChanger's own, chosen with `design-variants` in milestone 08 and recorded below. The user picks from accent presets; each preset's label color is set by contrast and meets WCAG AA in both modes.
- **Tokens:** Shot Studio's role names (`surface`, `raised`, `overlay`, `text`, `muted`, `faint`, `accent`, `accent-text`, `warning`, `danger`, `success`, `hairline`). Sizes, radii and row heights are tokens. Layering by lightness: frame, list, card, popover.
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

None yet. The `design-variants` skill adds each rule here with its date and the rejected variants with the reason each lost.

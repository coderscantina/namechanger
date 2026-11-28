# Milestone 09: Rule editor

## Outcome

The rule list reads like the name: users add, edit, reorder and nest every 1.0 part and change by mouse or keyboard, and see the effect on every file as they go.

## Dependencies and ownership

Requires 04 and 08. App owns the rule editor modules in `crates/namechanger-app`.

## Work

1. Rule rows for parts, nested changes and the Whole name section, with drag to reorder, nest and lift ([0002](../decisions/0002-parts-and-nested-changes.md)), and keyboard equivalents.
2. `⌘K` add-rule search across all parts and changes, inserting at the selection.
3. An editor for each part and change, with the parameters from the [rule model](../contracts/rule-model.md). Each row shows a one-line summary when collapsed ("Date taken, YYYY-MM-DD").
4. Date format input with live sample and a token reference popover.
5. Reformat Date: run the scan, show found formats with counts and ambiguities, pick source formats and target.
6. Smart Extract: pick a built-in pattern with matches highlighted in the list, or select a span in a file name to infer one, then edit the regex.
7. Regex rows show the parser error inline. Hash rows show progress and can be cancelled.
8. Adding a field from the inspector as a part at the selection.
9. Rule edits are on the same undo stack as renames.

## Acceptance criteria

- Each composition example from the rule model can be built in the editor and gives the same names as the core test.
- Drag and keyboard reordering and nesting produce the same list, verified through the control socket.
- The Reformat Date flow turns `09.01.2024` names in the demo tree into `2024-01-09` (the batch has `31.03.2024`, so it reads day first).
- Pick-by-example extracts the episode code from the demo TV files.
- Screenshots of every editor in dark and light, English and German.

## Evidence and handoff

Report in `docs/evidence/m09-rule-editor.md`, screenshots in `evidence/m09/`. Consumed by 10.

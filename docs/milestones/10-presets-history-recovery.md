# Milestone 10: Presets, history and recovery

## Outcome

Users save and reuse rule lists as presets, undo any earlier rename with its rules, and never lose files to a crash. Filters and import options are in the UI.

## Dependencies and ownership

Requires 05, 06 and 09. App owns the presets, history, filter and recovery UI in `crates/namechanger-app`.

## Work

1. Save, rename, duplicate, delete and apply presets; import and export preset files. Presets from the CLI show up.
2. Undo and redo of applies restore names and the rule list, across restarts. A history view lists past applies with counts and lets the user undo one.
3. The recovery prompt at launch for an interrupted apply.
4. Filters in the file list (kind, name, size, regex, EXIF date) and import options (subfolders, hidden files).
5. Make unique from the conflict summary.
6. Settings: theme override, accent preset, double-extension list, language.

## Acceptance criteria

- A preset saved in the app applies identically from the CLI and back.
- Quit after an apply, relaunch, undo: names and rules restored.
- A crash test (test hook) leads to the recovery prompt and both choices work.
- Filters change the batch and the Serializer numbering follows.
- Screenshots of every new surface in dark and light, English and German.

## Evidence and handoff

Report in `docs/evidence/m10-presets-history-recovery.md`, screenshots in `evidence/m10/`. Consumed by 12.

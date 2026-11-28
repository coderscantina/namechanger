# Milestone 08: App shell and design

## Outcome

The real app window: drop or open files, see them in a fast list with a live preview of a starter rule list, inspect a file's metadata, in a look that is clearly NameChanger's own, in dark and light, in English and German.

## Dependencies and ownership

Requires 02, 05 and 06 (and through them 03 and 04). App owns `crates/namechanger-app`, the design tokens, the locale catalogs and `docs/design.md`.

## Work

1. Run `design-variants` for the main window (rule list, file list, inspector, Apply bar) and the accent. Record the winner and the rejected variants in [design.md](../design.md#settled-rules).
2. Tokens for both themes and the accent presets, all pairs at WCAG AA. Theme follows the system with an override.
3. The window layout, the empty state as one drop target, drop and open panel import through fs.
4. The virtualized file list from the spike, promoted: old and new name, changed span tint, status with reason, keyboard selection, sorting.
5. The preview pipeline: background recompute with generation numbers, synchronous fast path for name-only lists, metadata loading with progress for the fields a list needs.
6. The inspector: every metadata field of the selected file.
7. Locale catalogs for English and German with a typed key per string, so a missing key fails the build; `cargo xtask locales` checks both catalogs have the same keys.
8. The Apply bar wired to fs with a minimal rule list (Original Name, Extension) so a real rename works end to end.

## Acceptance criteria

- 10k demo files: typing in a Text part updates every row within one frame, measured.
- Apply renames the demo tree and the list shows the new names.
- Screenshots at 1440x900 and 960x600 in dark and light, English and German, with nothing clipped.
- Every interactive element is reachable by keyboard; shortcuts in tooltips.

## Evidence and handoff

Report in `docs/evidence/m08-app-shell-and-design.md`, screenshots in `evidence/m08/`. Consumed by 09, 10 and 11.

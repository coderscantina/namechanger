# Milestone 07: CLI

## Outcome

`namechanger` applies a preset to paths from a terminal or script, shows what it would do by default, and shares presets, history and undo with the app.

## Dependencies and ownership

Requires 03, 04, 05 and 06. Core owns `crates/namechanger-cli`.

## Work

1. `namechanger rename --preset <name|path> [--recursive] [--hidden] [--filter ...] <paths>`: prints old and new names with conflicts and warnings, changes nothing. `--apply` renames. `--json` prints the plan as JSON lines for scripts.
2. `namechanger presets list|show|export|import`.
3. `namechanger history`, `namechanger undo [<id>]`, `namechanger redo`.
4. `namechanger scan-dates <paths>`: the Reformat Date scan report.
5. Recovery runs before any applying command, with a prompt or `--recover rollback|finish`.
6. Exit codes: 0 done, 1 conflicts or errors, 2 usage. Output respects `NO_COLOR` and is plain when not a terminal.

## Acceptance criteria

- A preset saved by the app (fixture) renames the demo tree identically to the core test expectations.
- Without `--apply` nothing on disk changes, checked by tree checksums.
- `undo` after an app apply restores names (journal shared).
- Conflicts exit 1 and list every conflicting row with its reason.

## Evidence and handoff

Report in `docs/evidence/m07-cli.md` with sample sessions. Consumed by 12; the Demo section of `AGENTS.md` gains the CLI commands.

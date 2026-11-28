# Milestone 05: Apply, journal and undo

## Outcome

A plan from core is applied safely on real volumes, every apply is journaled, and undo, redo and crash recovery restore names and rules exactly.

## Dependencies and ownership

Requires 03. Platform owns the apply, volume facts and journal modules in `crates/namechanger-fs` and the IO half of `docs/contracts/rename-plan.md`.

## Work

1. Volume facts per folder: case sensitivity and normalization behavior, on macOS and Linux.
2. Apply with exclusive renames (`renamex_np` with `RENAME_EXCL`, `renameat2` with `RENAME_NOREPLACE`), identity checks before each step, stop on failure.
3. The journal writer: header and plan fsynced before the first rename, buffered `done` lines, footer ([0004](../decisions/0004-persistent-rename-journal.md)).
4. Undo and redo as journal entries, skipping and reporting changed files.
5. Recovery of an entry without a footer: roll back or finish, temp names always resolved.
6. History listing and pruning to the newest 100 entries.

## Acceptance criteria

- Swaps, a three-file cycle, case-only renames and folder-before-contents renames succeed on APFS and on a case-sensitive volume (an `hdiutil` image on macOS, ext4 on Linux).
- A file created at a target after validation is never overwritten; the apply stops and reports it.
- Killing the process during a 10k apply (test hook after step N) leaves a journal that recovery rolls back or finishes with every file accounted for.
- Undo after restart restores every name and the rule list; redo reapplies.
- 10k renames on local APFS complete in at most 2 s on the floor machine.

## Evidence and handoff

Report in `docs/evidence/m05-apply-journal-undo.md` with the crash test log and timings. Consumed by 07 and 10.

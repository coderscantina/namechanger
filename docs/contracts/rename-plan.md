# Rename plan and journal

Owned by Core (plan building, validation, conflict detection) and Platform (filesystem facts, apply, journal IO, undo). Decisions behind it: [0004](../decisions/0004-persistent-rename-journal.md) and [0005](../decisions/0005-block-conflicts-safe-apply.md).

## Items

An item is one file, folder or package in the list: its absolute path, its file identity (`dev`, `inode`), size, modification time, and the import root it came from. Identity and mtime detect a file that was replaced or changed between preview and apply.

A rename only changes the last path component. It never moves an item to another folder.

## Name validation

Per platform, checked on every new name:

| Rule | macOS | Linux | Severity |
| --- | --- | --- | --- |
| Empty, `.` or `..` | yes | yes | conflict |
| Contains `/` or NUL | yes | yes | conflict |
| Contains `:` (Finder shows it as `/`) | yes | no | conflict |
| Longer than 255 bytes in UTF-8 | yes | yes | conflict |
| Starts with `.` (file becomes hidden) | yes | yes | warning |
| Leading or trailing whitespace, trailing dot | yes | yes | warning |

Only renamed rows are validated, so an existing odd name that stays as it is never blocks Apply. A row whose original name is not valid UTF-8 is a conflict: no rule can rebuild it.

## Conflicts

Names are compared the way the target volume compares them. `namechanger-fs` reports per volume whether it is case-sensitive (`pathconf(_PC_CASE_SENSITIVE)` on macOS, assumed sensitive on Linux unless the filesystem says otherwise) and whether it is normalization-insensitive (APFS and HFS+ are). Core compares the NFC form when the volume is normalization-insensitive and the exact bytes otherwise, lowercased when the volume is case-insensitive. New names are written exactly as composed.

Core gets one `Folder` per parent folder of the batch: its `VolumeFacts` and the names of every entry in it, batch items and filtered-out rows included. `fs` builds them at import; core keys the names once, so each keystroke only compares. A folder without a `Folder` is compared as case- and normalization-insensitive with no known entries.

A row is in conflict when:

- two items in the batch get the same new name in the same folder;
- the new name matches an existing entry in that folder that is not in the batch, or is in the batch but not renamed away (a filtered-out row is not in the batch);
- the new name fails validation;
- its rule list is invalid (a bad regex).

Swaps (`a` to `b`, `b` to `a`), longer cycles and case-only renames (`a.txt` to `A.txt`) are not conflicts.

Apply is disabled while any conflict exists. **Make unique** appends ` 2`, ` 3`, ... before the extension to every clashing name after the first in display order, choosing the lowest counter that is free. An entry that stays in the folder counts as first, so a row that clashes with one gets a counter too. A counter is free when no staying entry and no other row's new name holds it. It is recorded as a `make_unique` row in the Whole name section (`RuleList::add_make_unique`), so the user sees it in the list and undo removes it with the rest of the rules. The row is evaluated on every preview, after the other Whole name changes, so it keeps names unique when the list changes.

## Apply order

The plan is a list of steps, each `rename(from, to)` within one folder, carrying the index of its item so the identity check knows which `dev` and `ino` to expect. `build_plan` refuses a batch with conflicts.

1. Folders are renamed after everything inside them, deepest path first, so earlier steps never refer to a renamed parent.
2. Within a folder, a step whose target is free runs first. A step whose target is freed by another step waits for it (topological order).
3. Each cycle is broken by moving one member, the first in display order, to a temp name `.namechanger-<journal id>-<n>` in the same folder, finishing the rest of the cycle, then renaming the temp to its target. `n` counts from 1 across the whole plan.
4. Case-only and normalization-only renames always hop through a temp name, because some volumes (SMB, exFAT) refuse a direct one. A rename is case-only when the names are equal ignoring case and Unicode form, whatever the volume. On a case-sensitive volume such a hop still waits for its target to be freed, so swapping `a.txt` and `A.txt` works.

Folders of equal depth run in path order, and steps within a folder in display order where the dependencies allow, so the same batch always gives the same plan.

Every step uses an exclusive rename: `renamex_np(..., RENAME_EXCL)` on macOS, `renameat2(..., RENAME_NOREPLACE)` on Linux. Before each step, the source's identity is checked against the item. A step that fails (gone, changed, target appeared, permission) stops the apply, and the journal records where it stopped. The user then chooses to roll back the completed steps or keep them.

## Journal

One file per apply in `<data dir>/journal/<id>.jsonl`, where `<id>` is a sortable timestamp id. JSON lines, written and fsynced in this order:

1. A header line: `{"v":1,"id":"...","created":"<RFC 3339>","platform":"macos","preset":{...},"items":<count>}`. `preset` is the full rule list in the [preset format](preset-format.md) as a TOML string, so undo can restore the rules.
2. One `plan` line per step: `{"step":n,"from":"<path>","to":"<path>","dev":..,"ino":..}`, before any rename runs.
3. One `done` line per step as it completes: `{"done":n}`.
4. A footer: `{"complete":true}` or `{"stopped":n,"error":"..."}`.

Undo writes its own journal file whose header names the entry it reverses (`"undoes":"<id>"`). Redo reverses an undo the same way: the newest redoable undo, or a given one while no apply has followed it and it has not been redone. The history is the list of journal files; the app and the CLI read the same one. The newest 100 entries are kept.

**Recovery:** at launch, and before any CLI command that applies, a journal without a footer means an apply was interrupted. The user is offered to roll back its `done` steps or finish the remaining ones, and is told how far it got: how many of the entry's items had a rename run ("40 of 65"), worked out from where the files are now, since the last `done` lines may not have been written. Temp names from step 3 are always resolved by recovery.

**Undo** reverses the `done` steps of an entry in reverse order, with the same identity checks and exclusive renames. A step whose file is gone or changed is skipped and reported; the rest proceed. Undo also restores the rule list from the header.

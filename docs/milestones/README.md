# Implementation milestones

Mark a milestone complete only after its acceptance criteria pass and an evidence report is linked here.

## Sequence and gates

| ID | Milestone | Dependencies | Owner | Status |
| --- | --- | --- | --- | --- |
| 01 | [Contracts, fixtures and workspace](01-contracts-and-fixtures.md) | none | Release, Core | Built on macOS ([m01](../evidence/m01-contracts-and-fixtures.md)); CI never ran (no remote) |
| 02 | [gpui spike gate](02-gpui-spike-gate.md) | 01 | App | Go on macOS ([m02](../evidence/m02-gpui-spike-gate.md)); Linux and floor machine pending |
| 03 | [Rename engine](03-rename-engine.md) | 01 | Core | Built ([m03](../evidence/m03-rename-engine.md)); floor machine pending |
| 04 | [Metadata and hashes](04-metadata-and-hashes.md) | 01 | Platform | Built ([m04](../evidence/m04-metadata-and-hashes.md)); floor machine pending |
| 05 | [Apply, journal and undo](05-apply-journal-undo.md) | 03 | Platform | Built on macOS ([m05](../evidence/m05-apply-journal-undo.md)); ext4 and floor machine pending |
| 06 | [Import and filter](06-import-and-filter.md) | 01, 04 | Platform | Built on macOS ([m06](../evidence/m06-import-and-filter.md)); floor machine pending |
| 07 | [CLI](07-cli.md) | 03, 04, 05, 06 | Core | Complete ([m07](../evidence/m07-cli.md)) |
| 08 | [App shell and design](08-app-shell-and-design.md) | 02, 05, 06 | App | Built ([m08](../evidence/m08-app-shell-and-design.md)); idle floor-machine typing run pending |
| 09 | [Rule editor](09-rule-editor.md) | 04, 08 | App | Complete ([m09](../evidence/m09-rule-editor.md)) |
| 10 | [Presets, history and recovery](10-presets-history-recovery.md) | 05, 06, 09 | App | Complete ([m10](../evidence/m10-presets-history-recovery.md)) |
| 11 | [Packaging and system integration](11-packaging-and-integration.md) | 02, 08 | Release | Built on macOS ([m11](../evidence/m11-packaging-and-integration.md)); notarized DMG and Linux pending |
| 12 | [Release gate](12-release-gate.md) | all | Release | Blocked on secrets, remote, Linux and floor machine ([m12](../evidence/m12-release-gate.md)) |

01 comes first. Once it lands, 02, 03 and 04 run in parallel. 05 follows 03 and 06 follows 04. Once the spike passes and 05 and 06 are in, 07 and 08 run in parallel, then 09 and 11. 10 needs the editor and the journal. 12 is last.

02 is a go/no-go gate: if gpui fails the spike, the UI milestones stop and the failure goes to Mike with alternatives. 03 to 07 do not depend on it.

## Open decisions

- Memory targets: restate 60 MB idle and 150 MB with 10k files as physical footprint, not RSS. Any AppKit window idles at about 82 MB RSS; the app is 36 MB and 58 MB footprint. Recommend yes ([m02](../evidence/m02-gpui-spike-gate.md), [m12](../evidence/m12-release-gate.md)).
- Design picks from milestones 08, 09 and 10 (layout, Lagoon accent, editor rows, presets popover, History sheet) are Proposed in [design.md](../design.md#settled-rules). Recommend rating them with `design-variants` before the first release.
- Make unique is a live Whole name change (`make_unique`), not the one-off edit [rename-plan](../contracts/rename-plan.md) first described. Recommend keeping it: it stays correct as files change.
- A click on a preset applies it (undoable). Recommend keeping it.
- An empty metadata fallback leaves a leading space (`" 001.jpg"`). Recommend trimming whitespace from the composed stem in core.

## Prerequisites from Mike

- A GitHub remote `coderscantina/namechanger`, so CI runs (Linux has never been built).
- The Coder's Cantina signing secrets on the `coderscantina/namechanger` repo before milestone 12 (the same names Shot Studio uses).
- A Linux x64 reference machine with Wayland for the targets in milestone 12.

## Known gaps

Found by agents and waiting for a task. Remove a line when it's fixed.

- The DMG is 11.93 MB against 12 MB. Switch to LZFSE (`-format ULFO`) if it grows.
- At 1440 px the New name column truncates while the Status column and the empty Info pane keep their width.
- Seen and left in the polish pass: faint empty-state border in dark, mid-word breaks in the inspector, raw regex as a custom Smart Extract summary, the floating inspector covering Rename at 960 px, the accent row wrapping in Settings.
- Undo and recovery know files only by `dev` and `inode` (the journal's `Step` has no size or mtime). A file deleted and recreated under the same name can reuse the inode on ext4, and undo then renames the newcomer. Adding size and mtime to `journal::Step` closes it.
- Object Recognition and Location rules need a 1.1 milestone with its own privacy design ([0008](../decisions/0008-offline-only-heavy-rules-deferred.md)).

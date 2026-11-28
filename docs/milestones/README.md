# Implementation milestones

Mark a milestone complete only after its acceptance criteria pass and an evidence report is linked here.

## Sequence and gates

| ID | Milestone | Dependencies | Owner | Status |
| --- | --- | --- | --- | --- |
| 01 | [Contracts, fixtures and workspace](01-contracts-and-fixtures.md) | none | Release, Core | Planned |
| 02 | [gpui spike gate](02-gpui-spike-gate.md) | 01 | App | Planned |
| 03 | [Rename engine](03-rename-engine.md) | 01 | Core | Planned |
| 04 | [Metadata and hashes](04-metadata-and-hashes.md) | 01 | Platform | Planned |
| 05 | [Apply, journal and undo](05-apply-journal-undo.md) | 03 | Platform | Planned |
| 06 | [Import and filter](06-import-and-filter.md) | 01, 04 | Platform | Planned |
| 07 | [CLI](07-cli.md) | 03, 04, 05, 06 | Core | Planned |
| 08 | [App shell and design](08-app-shell-and-design.md) | 02, 05, 06 | App | Planned |
| 09 | [Rule editor](09-rule-editor.md) | 04, 08 | App | Planned |
| 10 | [Presets, history and recovery](10-presets-history-recovery.md) | 05, 06, 09 | App | Planned |
| 11 | [Packaging and system integration](11-packaging-and-integration.md) | 02, 08 | Release | Planned |
| 12 | [Release gate](12-release-gate.md) | all | Release | Planned |

01 comes first. Once it lands, 02, 03 and 04 run in parallel. 05 follows 03 and 06 follows 04. Once the spike passes and 05 and 06 are in, 07 and 08 run in parallel, then 09 and 11. 10 needs the editor and the journal. 12 is last.

02 is a go/no-go gate: if gpui fails the spike, the UI milestones stop and the failure goes to Mike with alternatives. 03 to 07 do not depend on it.

## Open decisions

None. Every answer from the kickoff on 2026-11-28 is recorded as Adopted.

## Prerequisites from Mike

- The Coder's Cantina signing secrets on the `coderscantina/namechanger` repo before milestone 12 (the same names Shot Studio uses).
- A Linux x64 reference machine with Wayland for the targets in milestone 12.

## Known gaps

Found by agents and waiting for a task. Remove a line when it's fixed.

- Object Recognition and Location rules need a 1.1 milestone with its own privacy design ([0008](../decisions/0008-offline-only-heavy-rules-deferred.md)).

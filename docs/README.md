# NameChanger development handoff

An open-source, gpui-based rewrite of the macOS batch renamer NameChanger, for macOS and Linux, with a CLI on the same core. It sets the bar for renamer UX: the rule list reads like the name, the preview is live for thousands of files, and every apply can be undone.

## Read in this order

1. [Technical briefing](technical-briefing.md): scope, architecture, compatibility, targets, release requirements.
2. [Rule model](contracts/rule-model.md): parts, changes, every rule type and how a name is composed.
3. [Rename plan and journal](contracts/rename-plan.md): validation, conflicts, apply order, the journal and undo.
4. [Preset format](contracts/preset-format.md): the versioned TOML file presets and journal snapshots use.
5. [Milestone index](milestones/README.md): dependency order, parallel work, briefs.
6. [Development workflow](development-workflow.md): ownership, shared interfaces, completion evidence.
7. [Design](design.md): visual defaults and settled rules, for every UI task.
8. [Decisions](decisions/): the records behind the briefing. Read the ones your milestone links.

## Requirements that drive the design

| Constraint | Consequence |
| --- | --- |
| Preview of 10k files recomputes within one frame | Rules are pure functions in `namechanger-core`, metadata is loaded once and cached, the list is virtualized ([0001](decisions/0001-headless-core-two-front-ends.md)) |
| DMG at most 12 MB, idle memory at most 60 MB | No bundled ML or geodata, LTO and strip in release, every dependency justified in the workspace ([0008](decisions/0008-offline-only-heavy-rules-deferred.md)) |
| Every apply can be undone, even after a crash | A journal is written before the first rename and updated per step ([0004](decisions/0004-persistent-rename-journal.md)) |
| Swaps, cycles and case-only renames always work | The planner orders renames and routes through temp names ([0005](decisions/0005-block-conflicts-safe-apply.md)) |
| macOS and Linux from one codebase | Platform facts (volume case sensitivity, file kind, creation time) sit behind `namechanger-fs` and `namechanger-meta` ([0007](decisions/0007-platforms-license-distribution.md)) |
| Nothing leaves the machine | No network code in 1.0 ([0008](decisions/0008-offline-only-heavy-rules-deferred.md)) |

## References

Pinned in [sources/manifest.json](../sources/manifest.json):

- Shot Studio (`coderscantina/shot-studio`, Mike's sibling gpui app): workspace layout, pins, packaging, release flow and this doc set. MIT.
- gpui (`gpui-pre =0.3.14`) and gpui-component (`=0.11.0`): UI framework and widgets. Apache-2.0.
- NameChanger 3.4.4 by MRR Software: the product replaced. Proprietary donationware, used for feature parity only, no code.
- f2 (`ayoisaiah/f2` v2.2.2) and rnr (`ismaelgv/rnr` v0.5.1): CLI renamers whose dry-run, conflict checks and undo journal informed the plan contract. MIT.

## Evidence and status

Reports go under `evidence/` as `mNN-<slug>.md`, with screenshots in `evidence/mNN/`. A report states the source revision, command, fixture, machine, OS version, result and what was not verified. Personal files, secrets and the 100k-file workload stay outside Git. [STATUS.md](STATUS.md) is the handover between threads.

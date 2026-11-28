# Development workflow

Use this document when taking work, changing a shared interface or closing a milestone. Scope lives in [the technical briefing](technical-briefing.md), acceptance criteria in [the milestone briefs](milestones/README.md).

## Begin an assignment

Read the assigned milestone, its dependencies and the decisions it links. State the files the task owns, the interface it consumes, the behavior it adds and the check that will exercise it. Read the existing code before editing.

One task is one usable behavior, small enough to review in one pass: a Serializer that restarts per folder, a three-file cycle that renames cleanly, a row that drags under another part. A milestone holds several tasks, and its gate requires their integrated behavior.

Briefs are written for an agent that knows nothing of earlier conversations.

## Roles and module ownership

Roles are responsibilities, not people. One agent can hold several.

| Module | Owned paths | Owner | Interface and test surface |
| --- | --- | --- | --- |
| Rule model and plan | `crates/namechanger-core`, `docs/contracts/` | Core | Compose names from a rule list, scan dates, infer Smart Extract patterns, validate names, build a plan with conflicts from supplied volume facts, load and migrate presets. Pure functions, table tests |
| Metadata | `crates/namechanger-meta` | Platform | `MetadataSource` for EXIF, audio, PDF, file fields and hashes, field-selective, cached by file identity. Tests on generated fixtures |
| Filesystem | `crates/namechanger-fs` | Platform | Import walk, filters, volume facts, exclusive apply, journal, undo, recovery. Tests in temp dirs on real volumes |
| CLI | `crates/namechanger-cli` | Core | `namechanger` subcommands, dry run by default, exit codes. Tests run the binary on fixture trees |
| App | `crates/namechanger-app`, design tokens, locale catalogs | App | gpui window, rule editor, file list, inspector, presets and history UI. Checked through the control socket and screenshots |
| Workspace and release | root `Cargo.toml`, `.github/`, `scripts/`, `packaging/`, `sources/`, `crates/xtask` | Release | Checks, CI, fixture generator, benchmarks, bundle, signing, AppImage, `release.sh` |

Keep modules deep with small interfaces. The app never composes a name or touches a file itself, it calls core and fs. The CLI calls the same functions the app does. Add a seam only when a second real implementation exists (macOS and Linux volume facts are one).

## Shared changes

- **Contracts**: Core owns `docs/contracts/`. A task that needs a new rule parameter or journal field proposes it in the contract first, with an example and a test, and bumps the preset `schema` when the format changes.
- **Workspace `Cargo.toml`**: Release integrates new dependencies and pins. Each deliberate pin gets a one-line comment. A dependency that brings network code is refused ([0008](decisions/0008-offline-only-heavy-rules-deferred.md)).
- **Design tokens and shared components**: App owns them. Screen tasks use them instead of local substitutes. Settled visual rules go into [design.md](design.md).
- **Locale catalogs**: App owns them. Every new string lands in English and German in the same change.

## Parallel work

Each implementing subagent gets its own git worktree under `.claude/worktrees/` and a task branch. All worktrees share `CARGO_TARGET_DIR=$HOME/.cache/namechanger-target`. Check free disk before starting several. Task branches merge into one integration branch. At closeout the worktrees and merged branches are removed, and no work exists only in a worktree. Merging the integration branch into `main` needs Mike's go.

## Decisions

Write a record under `docs/decisions/` for a choice that affects several modules: problem, constraints, choice, rejected alternatives, consequences, affected contracts. Only an answer Mike gave is Adopted. A recommendation waiting for him is Proposed and gets a line in the milestone index's open decisions.

Relaxing scope, targets or the privacy rules is Mike's decision. For a failing gate, report the failing workload, the root cause evidence and alternatives that keep the requirement. Mark dependent work gated and carry on with independent tasks.

## Testing

- Correctness runs on the small generated fixture set, capacity and the [targets](technical-briefing.md#targets) on the 100k-file set, both from `cargo xtask fixtures` once milestone 01 adds it ([0009](decisions/0009-generated-fixtures-only.md)).
- Test through real interfaces: real renames in temp dirs, on APFS and on a case-sensitive volume (a disk image made with `hdiutil` on macOS, ext4 on Linux). Mock only what can't run in CI, and say so in the report.
- Rule behavior is table-tested in core: input name, metadata, rule list, expected name. The composition examples in the [rule model](contracts/rule-model.md#composition-examples) are tests.
- Time comes in as a parameter (`now` for the Date part, timestamps for the journal), so tests control it.
- Before closing a UI milestone, look at every changed screen at 1440x900 in dark and light, check keyboard focus and shortcuts, check the German strings fit, and store screenshots in `evidence/mNN/`.
- Performance numbers come from release builds on the reference machines and state the fixture, commit and OS version.

## Completion report

Each task handoff states:

- Behavior delivered and files changed.
- Interface or contract changes.
- Checks run and their outcomes, including failed or unavailable ones.
- Evidence locations and fixture or source revisions.
- Remaining work and the next task that consumes this result.

A milestone closes only when every acceptance criterion has evidence. Set its status to complete and link the report in the index. A task with placeholders, skipped fixtures or unresolved failures stays in progress. Then update [STATUS.md](STATUS.md).

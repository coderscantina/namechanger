# Status

Updated 2026-11-28. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: the kickoff doc set only (`8cf879c`).
- `milestone/1.0`: the integration branch with milestones 01 to 12 and two polish passes merged. fmt, clippy `-D warnings`, 190 workspace tests and `cargo xtask locales` pass on macOS. It waits for Mike's go to merge into `main`.
- No task branches, no worktrees.

## Uncommitted work

None.

## Running

None. Build caches: `~/.cache/namechanger-target` (about 12 GB, regenerable).

## Waiting on Mike

- Merge `milestone/1.0` into `main`. Recommend yes: everything that can be checked on this Mac passes.
- A GitHub remote, the signing secrets on the repo and a Linux machine: they block CI, the Linux build, notarization and milestone 12.
- 5 product decisions in the [milestone index](milestones/README.md#open-decisions).

## Next

1. Push to a remote and get the first CI run on `ubuntu-latest`; fix the Linux build ([01](milestones/01-contracts-and-fixtures.md)).
2. Measure the targets on the M1 Air and a Linux box with `cargo xtask bench` ([12](milestones/12-release-gate.md)).
3. Cut a pre-release with `release.sh` once secrets are in place ([12](milestones/12-release-gate.md)).

# Status

Updated 2026-11-28. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main` on `github.com/coderscantina/namechanger` (public) is the branch of record. It holds milestones 01 to 12 and the `🔖 release 26.11.28` commit tagged `v26.11.28`. CI is green on macOS and Ubuntu.
- No other branches, no worktrees.

## Uncommitted work

None.

## Running

None. `dist/` holds a local NameChanger.app and `NameChanger-26.11.28.dmg`, Developer ID signed, notarized and stapled, built from the release commit. Build cache: `~/.cache/namechanger-target`.

## Waiting on Mike

- 5 product decisions in the [milestone index](milestones/README.md#open-decisions).
- Trust the tap (`brew trust coderscantina/tap`) if `brew audit` and `brew install` should run on this machine.

## Next

1. Install from the tap on a clean macOS 26 account and confirm no Gatekeeper prompt ([11](milestones/11-packaging-and-integration.md)).
2. Run the AppImage on a Linux desktop under Wayland and X11 ([11](milestones/11-packaging-and-integration.md)).
3. Measure the targets on the M1 Air and a Linux box with the bench ([12](milestones/12-release-gate.md)).

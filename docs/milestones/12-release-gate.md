# Milestone 12: Release gate

## Outcome

NameChanger 1.0 is released: every target measured on the reference machines, an end-to-end run passes on both platforms, and the release flow produces signed artifacts and the cask.

## Dependencies and ownership

Requires every other milestone. Release owns `release.sh`, `.github/workflows/release.yml`, the README and `docs/evidence/m12-release-gate.md`.

## Work

1. `release.sh` from Shot Studio: main only, clean tree, CalVer, `cargo update --workspace`, licenses, gitmoji CHANGELOG section, `🔖 release X` commit, tag `vX-<sha>`, never pushes, prints the push command ([0007](../decisions/0007-platforms-license-distribution.md)).
2. The Release workflow: tag check, wait for CI, macOS job signing and notarizing with the org secrets, Linux jobs building tarballs and AppImages, a GitHub release with notes from the CHANGELOG, cask values printed for the tap.
3. `cargo xtask bench` measuring every [target](../technical-briefing.md#targets) and writing JSON lines.
4. An end-to-end run per platform on a fresh copy of the demo tree: import recursively, filter, build the photo, music and document presets from the rule model examples, apply, quit, relaunch, undo, CLI undo of a CLI apply.
5. The public README: what it does, dark screenshots, install via Homebrew and AppImage, CLI usage, independence from MRR Software.

## Acceptance criteria

- Every target in the briefing is met on the M1 Air and the Linux x64 machine, or the miss is reported to Mike with evidence and alternatives.
- The end-to-end run passes on both platforms with no file lost, checked by tree checksums before and after undo.
- A dry run of `release.sh` and a tagged pre-release produce signed, notarized artifacts and a working cask install.
- Every milestone in the index is complete with its evidence linked.

## Evidence and handoff

Report in `docs/evidence/m12-release-gate.md` with the bench JSON, the end-to-end log and release links. After it, the 1.1 milestones for Object Recognition and Location can be planned.

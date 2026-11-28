# 0007: Platforms, license and distribution

Status: Adopted by Mike on 2026-11-28

## Problem

Where 1.0 runs, under which license and how it reaches users.

## Choice

- macOS 26 or newer on Apple Silicon: signed, notarized DMG on GitHub Releases plus a cask in `coderscantina/homebrew-tap`. Not sandboxed, not on the App Store. Signing reuses the Coder's Cantina org secrets Shot Studio uses.
- Linux x64 and arm64, Wayland and X11: tarball and AppImage on GitHub Releases.
- MIT license. CalVer `YY.M.D` (same-day second release `.2`), tag `vYY.M.D` (Mike chose plain tags for the first release, 2026-11-28, as in Compactor), `release.sh` never pushes, gitmoji CHANGELOG, cargo-about third-party licenses in the bundle. Copied from Shot Studio's 0006.

## Rejected alternatives

- Windows in 1.0: triples packaging and test work.
- Flatpak: its sandbox and document portal fight a renamer that needs whole folders.
- macOS 15+ universal: bigger bundle, more test surface.
- GPL-3.0, SemVer.

## Consequences

Platform specifics (created and added dates, file kind, volume facts, Services) sit behind `namechanger-fs` and `namechanger-meta`. CI runs on macOS and Linux.

## Affected contracts

None.

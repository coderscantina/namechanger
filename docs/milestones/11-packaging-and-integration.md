# Milestone 11: Packaging and system integration

## Outcome

NameChanger installs like a native app on macOS and Linux, opens files from the Dock, `open -a`, the Finder Services menu and Linux file managers, and the bundles meet the size targets.

## Dependencies and ownership

Requires 02 and 08. Release owns `scripts/`, `packaging/` and the workflows.

## Work

1. `scripts/bundle.sh` from Shot Studio: `.app` with `Info.plist` template, icon, LICENSE and THIRD-PARTY-LICENSES.md, hardened-runtime signing (ad hoc without an identity), notarization and DMG with `NOTARIZE=1`. No extra entitlements.
2. Open documents: Dock drops and `open -a` deliver paths to the running app; `CFBundleDocumentTypes` accepts any file and folder.
3. macOS Services: "Rename with NameChanger" on Finder selections through `NSServices`.
4. Linux: tarball with binary, `.desktop` file (`%F`), icons and licenses; an AppImage for x64 and arm64.
5. `scripts/licenses.sh` with cargo-about and `about.toml` accepting permissive licenses for both targets.
6. The Homebrew cask template in `packaging/homebrew/`.

## Acceptance criteria

- The signed DMG opens on a clean macOS 26 user account without a Gatekeeper warning (with secrets available), the app launches and accepts a Services request and a Dock drop.
- The AppImage runs on a clean Linux x64 and arm64 install under Wayland and X11 and accepts files from the file manager's "Open with".
- DMG at most 12 MB and binary at most 25 MB, measured.

## Evidence and handoff

Report in `docs/evidence/m11-packaging-and-integration.md` with sizes and screenshots. Consumed by 12.

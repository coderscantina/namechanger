# Milestone 11 evidence: packaging and system integration

Source: branch `task/m11-packaging`, based on `4afbe4d`. Machine: Apple M1 Pro 32 GB, macOS 27.2.1 (not the M1 Air floor machine). Rust 1.100.0, cargo-about 0.9.3.

## What was built

- `scripts/bundle.sh`: `cargo build --release --locked`, then `dist/NameChanger.app` (`namechanger-app` and the `namechanger` CLI in `Contents/MacOS`, `Info.plist` from `packaging/macos/Info.plist`, `AppIcon.icns`, `LICENSE`, `THIRD-PARTY-LICENSES.md`), hardened-runtime signing nested-first, and the UDZO DMG with an `/Applications` link. `SIGN_IDENTITY` signs with a Developer ID; `NOTARIZE=1` with `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` notarizes and staples app and DMG. Same flow as Shot Studio.
- `scripts/licenses.sh` and `about.toml`: cargo-about for `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, permissive licenses only (the run fails on anything else), plus the Geist and Hugeicons license files. Output `THIRD-PARTY-LICENSES.md`, 9.6k lines, generated in 16 s. The existing `sources/manifest.json` has no entries for Geist or Hugeicons, so the script reads their license files from `crates/namechanger-app/assets` instead of the manifest.
- `scripts/package-linux.sh`, `packaging/linux/namechanger.desktop` (`Exec=namechanger-app %F`, `MimeType=inode/directory;application/octet-stream;`, Utility): tarball and AppImage (via `appimagetool` when on PATH, else it says so; CI step is documented in the script header).
- `packaging/homebrew/namechanger.rb`: cask with livecheck on `v<ver>-<sha>`, `macos >= :tahoe`, `arch: :arm64`, `binary` for the CLI inside the bundle, zap paths.
- `scripts/app-icon.sh` and `packaging/macos/AppIcon.svg`: **placeholder icon** (an old name tag, an arrow, a new cyan tag in Lagoon `#22c8e0` on a dark tile). Produces `AppIcon.icns` and `packaging/linux/icons/{16,32,48,64,128,256,512}.png`. Replace the SVG when a designed icon exists.
- `crates/namechanger-app/src/os_open.rs`: gpui's `Application::on_open_urls` (exists in gpui-pre 0.3.14) feeds `file://` URLs through a channel into the open window's `Workspace::import`, or into a new window when none is open. A first open that arrives before launch finishes waits in the channel and becomes the initial import. An `NSServices` provider (objc2 `define_class!`, `setServicesProvider`) reads `public.file-url` from the service pasteboard into the same channel. Hooks in `main.rs`: `register` before `run`, `listen` after the window opens (the rest of that diff is rustfmt re-indenting the run closure; `git diff -w` shows 8 lines). One new dependency in the app crate: `async-channel` 2.5 (already in the lockfile through gpui, no network code).
- `Info.plist`: bundle id `com.coderscantina.namechanger`, `LSMinimumSystemVersion` 26.0, arm64, category utilities, `CFBundleDocumentTypes` for `public.item` and `public.folder` with `LSHandlerRank` Alternate, and an `NSServices` entry "Rename with NameChanger" (`NSMessage` `renameWithNameChanger`, `NSSendFileTypes` `public.item`, `NSRequiredContext` `NSApplicationIdentifier` `com.apple.finder`, so it appears for Finder selections only).

## Entitlements

None, and no entitlements file: the bundle is signed with `--options runtime` only. Opened with the hardened runtime, the app starts, renders through Metal and imports (screenshots below). So no JIT or unsigned-memory entitlement is needed (gpui compiles no code at run time, Metal shaders are prebuilt). Camera and audio entitlements from Shot Studio are dropped. No sandbox: the app renames files anywhere the user points it at, and drops and Services pass paths, not security-scoped bookmarks.

## Measurements

Run: `scripts/bundle.sh` (release build with fat LTO, 2 min on this machine).

| Item | Size | Target |
|---|---|---|
| `namechanger-app` (stripped) | 17 MB (18 MB on disk, 17.4 MiB) | at most 25 MB |
| `namechanger` CLI | 4.0 MB | none |
| `NameChanger.app` | 21 MB | none |
| `NameChanger-0.0.0.dmg` (UDZO) | 11,120 KB (10.9 MiB) | at most 12 MB |

Checks:

- `codesign --verify --deep --strict dist/NameChanger.app`: valid on disk, satisfies its Designated Requirement. `codesign -dvv`: identifier `com.coderscantina.namechanger`, flags `adhoc,runtime`.
- `spctl -a -vv dist/NameChanger.app`: `rejected`, as expected for an ad hoc signature.
- `shellcheck scripts/*.sh`: clean. `plutil -lint` on `Info.plist`: OK. `ruby -c` on the cask: Syntax OK.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`: pass (one new test, `os_open::tests::file_urls_become_decoded_paths`).

## Integration run

The ad hoc signed `dist/NameChanger.app` on the demo fixtures (`cargo xtask fixtures demo`), launched with `open -a <app> --env NAMECHANGER_CONTROL=1 --env NAMECHANGER_DATA_DIR=<scratch> <Photos>`:

1. Launch with a path: the window opens and imports Photos.
2. `open -a <app> <Music>` while running: the same window gains the Music files (screenshot `docs/evidence/m11/running-open-a.png`, 44 files). Dock drops arrive through the same `application:openURLs:` delegate call, which this exercises; a physical Dock drop was not performed.
3. Services: `lsregister -f` on the bundle and `pbs -update` list the entry in `pbs -dump_pboard` under `com.coderscantina.namechanger`. `NSPerformService("Rename with NameChanger", pasteboard)` from `osascript -l JavaScript`, with the demo `TV` folder on the pasteboard, returned true and the running window went from 44 to 49 files (`docs/evidence/m11/after-service.png`). The Finder context menu itself was not clicked.
4. Cleanup: app quit, bundle unregistered with `lsregister -u`, `pbs -update` rerun.

Screenshots came from `screencapture -l` run from the shell: the control socket's own `screenshot` fails when the app is started through `open`, because the app, not the terminal, is then the process that needs Screen Recording permission.

## Not verified

- Notarization, stapling and Gatekeeper on a clean macOS 26 account: need the Coder's Cantina org secrets, not available here. The notarize path in `bundle.sh` is copied from Shot Studio and unrun.
- Developer ID signing (only ad hoc ran).
- Everything Linux: the tarball, `.desktop` file validation (`desktop-file-validate` is not installed), the AppImage on x64 and arm64, Wayland and X11 "Open with", and the `#[cfg]` build of `os_open.rs` (it compiles to a channel that nothing feeds; command-line paths already import). `scripts/package-linux.sh` passed shellcheck only.
- The Finder Services menu by hand and a real Dock drop.
- An installed real copy: the Mac used here also has MRR's NameChanger 3.4.4 in `/Applications`, which registers a service with the same menu title. With both installed the Services menu shows two "Rename with NameChanger" entries. Ours is limited to Finder through `NSRequiredContext`.
- The cask was not run through `brew audit`.

## Follow-ups

- Replace the placeholder icon.
- The release workflow (milestone 12) calls `scripts/licenses.sh`, `scripts/bundle.sh` and `scripts/package-linux.sh` and installs `appimagetool`.
- Control-socket paths exceed the 104-byte `sun_path` limit when `TMPDIR` is long; unrelated to this milestone.

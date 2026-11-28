# Technical briefing

Revision 1, agreed with Mike on 2026-11-28.

Nothing described here is built or measured yet.

## Product contract

NameChanger renames many files at once by a list of rules the user can read top to bottom as the name it produces. It is for people who tidy photos, music, scans and downloads in bulk, from a casual user renaming a holiday folder to a developer scripting a preset in the CLI. It replaces MRR Software's NameChanger 3.4.4 (last released October 2022), which applies one rename mode per pass, has no presets and no undo.

Runtime shape: one native window per batch, a `namechanger` CLI, both calling the same core. No background agent, no network.

### First release includes

- **The rule list.** Every row is a part of the name. Parts above Original Name come before it, parts below come after. Drag a row to move it. A change nested under a part alters that part alone. A change in the Whole name section alters the composed name. See the [rule model](contracts/rule-model.md).
- **Parts:** Text, Original Name, Date, Serializer, EXIF Metadata, Audio Metadata, PDF Metadata, File Metadata, Smart Extract, Hash, Path Component, Extension.
- **Changes:** Find & Replace, Regular Expression, Insert, Move, Text Transform, Truncate, Remove Characters, and Date as a change (Reformat Date).
- **Numbering:** any start, step and padding, across the whole list or restarting in every folder.
- **Reformat Date:** scans the batch, reports which date formats it found with counts and ambiguities, then rewrites them, for example `09.01.2024` to `2024-09-01`.
- **EXIF:** date taken, camera model, lens model, ISO, aperture, shutter speed, focal length.
- **Cleanup:** UPPERCASE, lowercase, Capitalize; move a span elsewhere; truncate from either side; strip accents, punctuation, brackets or spaces with a row of switches.
- **Hashes:** MD5, SHA-1, SHA-256, SHA-512, CRC32.
- **Smart Extract:** built-in token patterns (dates, episode codes, track and version numbers, resolution, camera counters, years) and pick-by-example, where the user selects a span in one name and the app infers the pattern.
- **Import:** files and folders by drop, open panel, Dock icon, `open -a`, the macOS Services menu ("Rename with NameChanger") and Linux `.desktop` file arguments. Folders optionally with every subfolder. Files and folders are both renamable. Packages (`.app`, `.photoslibrary`) count as one file. Hidden files are skipped unless the user turns them on.
- **Filter:** by kind, name, size, regex and EXIF date. Filtered-out rows are neither renamed nor counted by the Serializer.
- **Inspect:** an inspector shows every metadata field of the selected file, and any field can be added as a part from there.
- **Live preview:** every row shows old and new name with the changed span highlighted, and a status: unchanged, renamed, warning (missing metadata, leading dot) or conflict (with its reason). Thousands of files stay responsive.
- **Conflicts block Apply,** with a one-click Make unique that adds a counter to clashing names. See [0005](decisions/0005-block-conflicts-safe-apply.md).
- **Presets:** save the rule list as a preset in a versioned TOML format ([preset format](contracts/preset-format.md)).
- **Undo and redo:** multi-level, persistent across restarts and crashes. Undo puts back the old names and the rules that produced them.
- **CLI:** `namechanger` applies a preset to paths, dry run by default, reads and writes the same presets and journal, and can undo.
- **Locales:** English and German, written together.
- **Themes:** dark and light, following the system, with accent presets.

### Out of scope for 1.0

- Object Recognition and Location rules (planned for 1.1, see [0008](decisions/0008-offline-only-heavy-rules-deferred.md)).
- Watchfolder and any background renaming.
- Importing NameChanger 2.x or 3.x settings: they have no documented preset format.
- Windows, Intel Macs, macOS before 26, Flatpak, the Mac App Store.
- Finder Sync or action extensions, Nautilus and Dolphin context actions.
- Telemetry, update checks, auto-update (auto-update comes after 1.0).
- Moving files between folders. A rename never changes a file's parent directory.

## Architecture

Rust edition 2024, `rust-version = "1.99"`, resolver 3, one cargo workspace. Stack pins in [0003](decisions/0003-gpui-pre-and-gpui-component.md): `gpui-pre =0.3.14`, `gpui-pre-platform =0.3.14` (features `font-kit`, `wayland`, plus X11), `gpui-component =0.11.0`. Dates use `jiff`, regex uses the `regex` crate (no lookaround, linear time). Metadata crates are picked and pinned in milestone 04.

| Crate | Owns | Depends on |
| --- | --- | --- |
| `namechanger-core` | Rule model, composition, Reformat Date scan, Smart Extract inference, name validation, plan building and conflict detection over supplied filesystem facts, preset and journal types. Pure, no IO | `jiff`, `regex`, `unicode-normalization`, `serde`, `toml` |
| `namechanger-meta` | Readers for EXIF, audio tags, PDF info, file metadata and hashes, behind one `MetadataSource` trait the core defines. Reads only the fields a rule asks for, caches by file identity | core |
| `namechanger-fs` | Import walk, filters, volume facts (case sensitivity, normalization), safe apply, journal IO, undo, crash recovery | core, meta |
| `namechanger-app` | gpui window, rule editor, file list, inspector, presets and history UI, locales, theme | core, meta, fs, gpui, gpui-component |
| `namechanger-cli` | The `namechanger` binary | core, meta, fs, `clap` |
| `xtask` | Fixture generator, benchmarks, locale drift check | core |

Process model: one process, the gpui main thread renders, the gpui background executor computes previews, metadata and hashes. Each preview computation carries a generation number and stale results are dropped. Name-only rule lists recompute synchronously when that stays within the frame budget. Hashing is cancellable and shows progress.

Patterns copied from Shot Studio:

| Shot Studio pattern | How NameChanger applies it |
| --- | --- |
| Headless core, thin front ends | `namechanger-core` is pure; app and CLI call the same functions ([0001](decisions/0001-headless-core-two-front-ends.md)) |
| Exact pins in `[workspace.dependencies]` with a comment each | Same, plus `sources/manifest.json` |
| gpui-component restyled by role tokens | Same tokens, own accent ([design](design.md)) |
| `scripts/bundle.sh`, `release.sh`, CI and Release workflows, cask | Same flow, plus a Linux tarball and AppImage job |
| CalVer, gitmoji CHANGELOG, cargo-about third-party licenses | Same ([0007](decisions/0007-platforms-license-distribution.md)) |
| Generated fixtures only | Generated file trees with real metadata ([0009](decisions/0009-generated-fixtures-only.md)) |
| Control socket for driving a window | Same, for screenshots and UI tests |

Release profile: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`; milestone 02 measures whether `panic = "abort"` and `opt-level = "s"` for cold crates pay off.

## Data and compatibility

- Presets: `<data dir>/presets/*.toml`. Journal: `<data dir>/journal/`. Settings: `<data dir>/settings.toml`. The data dir is `~/Library/Application Support/com.coderscantina.namechanger/` on macOS and `$XDG_DATA_HOME/namechanger/` on Linux. App and CLI share it.
- The preset format has a `schema` number and migrations from day one, so every later version reads older presets ([0006](decisions/0006-versioned-toml-presets.md)).
- No import from NameChanger 2.x or 3.x.
- The name NameChanger is kept, with the trademark risk recorded in [0010](decisions/0010-keep-the-namechanger-name.md). Repo `github.com/coderscantina/namechanger`, bundle id `com.coderscantina.namechanger`, CLI `namechanger`.

## Security and privacy

- No network code in 1.0. A dependency that pulls in an HTTP client is rejected.
- The app is not sandboxed, signed with the hardened runtime, no extra entitlements.
- Renames never overwrite: they use `renamex_np(RENAME_EXCL)` on macOS and `renameat2(RENAME_NOREPLACE)` on Linux, so a file that appears after validation is never clobbered.
- File contents are only read for hashes and metadata headers. Nothing about the user's files is logged outside the journal.
- Tests and demos only rename inside temp dirs or `.demo/`.

## Targets

Agreed with Mike on 2026-11-28. Measured from release builds on an M1 MacBook Air with 8 GB (the floor machine, macOS 26) and one Linux x64 machine (Wayland), on the generated workloads.

| Measure | Target |
| --- | --- |
| DMG size | at most 12 MB |
| App binary, stripped | at most 25 MB |
| Idle memory, empty window | at most 60 MB RSS |
| Memory with 10k files loaded | at most 150 MB RSS |
| Cold start to first frame | at most 300 ms |
| Preview recompute, 10k files, name-only rules | at most 16 ms per keystroke |
| Import 100k files (one recursive folder) | at most 1.5 s |
| Apply 10k renames on a local APFS volume | at most 2 s |

Metadata and hash rules have no per-keystroke target: the first read shows progress, later recomputes use the cache and meet the name-only target.

## Release

MIT. macOS 26 or newer on Apple Silicon: signed, notarized DMG on GitHub Releases and a cask in `coderscantina/homebrew-tap`. Linux x64 and arm64, Wayland and X11: tarball and AppImage on GitHub Releases. CalVer `YY.M.D` with tag `vYY.M.D-<sha>`, `release.sh` never pushes. See [0007](decisions/0007-platforms-license-distribution.md).

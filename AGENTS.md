# NameChanger agent guide

NameChanger is an open-source batch file renamer for macOS and Linux (Rust, gpui) with a `namechanger` CLI on one headless core. It is for anyone who renames photos, music, scans and downloads in bulk, and replaces MRR Software's NameChanger 3.4.4 with a rule list that reads like the name it builds.

## Start here

Read [docs/README.md](docs/README.md) and follow its reading order. The technical briefing owns scope, the milestone index owns sequence and status, and the development workflow owns how you take, change and hand back work. Read [docs/STATUS.md](docs/STATUS.md) before starting.

## Rules that apply to every task

- Work from an assigned milestone or brief. Before editing, state the files you own, the interface you consume, the behavior you add and the check that proves it.
- Stay inside your file ownership. Changes to shared files (workspace `Cargo.toml`, the contracts in `docs/contracts/`, design tokens, the locale catalogs) go to their owner as a request.
- Regenerate generated files with the command that makes them. Never edit them by hand.
- Scope changes, relaxed targets and anything touching privacy or network access go to Mike. Routine choices inside the contract are yours.
- Never run a rename on files outside a temp dir or `.demo/`. Test data is generated, never personal files.
- A subagent in its own worktree commits its checked task to its task branch. Everything else waits until Mike asks for a commit.
- Hand back with the [completion report](docs/development-workflow.md#completion-report).

## Checks

Run the checks for the paths you changed. `rust-toolchain.toml` pins Rust 1.100.0 with rustfmt and clippy; if your default toolchain is older, rustup picks the pin up inside the repo.

- Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- Locales: `cargo xtask locales` lists keys that `crates/namechanger-app/locales/de.toml` lacks or adds against `en.toml`. The app build fails on the same drift, because `build.rs` generates one `i18n::Key` per English key. `cargo test -p namechanger-app` checks every text and surface pair of every accent at WCAG AA
- Presets: `cargo test -p namechanger-core --test preset` loads and round-trips every `fixtures/presets/schema-N.toml`
- Metadata: `cargo test -p namechanger-meta` reads every rule-model field from the correctness set and checks hashes against `shasum` and `md5`. Timings: `cargo run --release -p namechanger-meta --example bench -- exif 10000` and `-- cancel 1024`
- Fixtures: `cargo xtask fixtures [correctness|demo|capacity|all] [--out <dir>]` writes the sets and prints one manifest digest per set. Two runs of the same commit print the same digests. See [fixtures/README.md](fixtures/README.md)
- CLI: `cargo test -p namechanger-cli` runs the built binary on a generated correctness set with its own data dir: preset fixtures, dry run checksums, undo and redo, conflicts, JSON lines, recovery
- Import speed: `cargo run --release -p namechanger-fs --example import -- [folder] [runs]` imports the capacity set recursively and prints time to first batch, total and sort time
- Targets: `scripts/bundle.sh`, then `cargo run --release -p xtask -- bench [--out bench.jsonl] [--compare old.jsonl --fail-over 10] [--app <binary>]` measures every briefing target (DMG and binary size from `dist/`, cold start, idle and 10k-file memory as footprint and RSS from the release app with its own data dir, the 10k and 100k compose and preview rows, import of the 100k capacity set, apply of 10k renames) and writes one JSON line per measure. About a minute; the machine should be idle
- Apply and journal: `cargo test -p namechanger-fs` runs swaps, cycles, case-only and nested renames on the temp volume, undo and redo after a fresh `Journal::open`, and the 10k crash and recovery tests (`-- --nocapture` prints their tree checksums). `cargo test -p namechanger-fs --test apply -- --ignored` repeats the renames on a case-sensitive APFS image it creates and mounts with `hdiutil` (macOS only, detached at the end). Timings: `cargo run --release -p namechanger-fs --example bench -- 10000`
- Packaging: `scripts/bundle.sh` builds `dist/NameChanger.app` and the DMG (ad hoc signed without `SIGN_IDENTITY`; `NOTARIZE=1` with `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` notarizes). `scripts/package-linux.sh` builds the tarball and, with `appimagetool` on PATH, the AppImage, on Linux only. `scripts/licenses.sh` regenerates `THIRD-PARTY-LICENSES.md` (needs cargo-about 0.9.3). `scripts/app-icon.sh` regenerates the placeholder icons from `packaging/macos/AppIcon.svg`. Run `shellcheck release.sh scripts/*.sh` after editing any of them
- Release: `./release.sh --dry-run` prints the version, the CHANGELOG section (the `## Unreleased` notes, then the gitmoji commits since the last tag) and what would stop a release, and changes nothing. A real run (main only) commits `🔖 release YY.M.D`, tags `vYY.M.D-<sha>` and prints the push command; pushing the tag runs `.github/workflows/release.yml`. Run `actionlint` after editing a workflow
- System opens: `open -a dist/NameChanger.app <paths>` and Dock drops reach `crates/namechanger-app/src/os_open.rs` through gpui's `on_open_urls`. The Finder Services entry shows after `lsregister -f dist/NameChanger.app` and `/System/Library/CoreServices/pbs -update`; trigger it without Finder through `NSPerformService("Rename with NameChanger", pasteboard)` in `osascript -l JavaScript`. Unregister the dev bundle afterwards with `lsregister -u`
- The app pin: `cargo build -p namechanger-app`, and `grep -c '^name = "gpui-pre"$' Cargo.lock` prints 1. A second gpui means something pulled gpui from git

CI runs the three Rust checks on `macos-latest` and `ubuntu-latest`. Documentation names a command only after the code adds it.

## Demo

- Sample files: `cargo xtask fixtures demo` writes photos with EXIF, tagged MP3 and FLAC, PDFs with info, messy downloads and TV episodes to `.demo/demo/`. Rerun it to undo any rename made there
- The window: `cargo run -p namechanger-app -- <paths>` opens the window and imports the paths with every subfolder, as a drop would; without paths it shows the empty drop target. Copy `.demo/demo` to a temp dir first when you mean to press Rename, and set `NAMECHANGER_DATA_DIR` to a temp dir so settings and the journal stay out of your real data dir. `⌘K` adds a part or change at the selected rule row; Enter or a double-click opens a row's editor, Escape closes it, alt-arrows move, nest and lift rows, `⌘Z` and `⇧⌘Z` undo and redo rule edits and renames (a rename through the journal, with its rules). `⌘P` opens the presets popover in the Rules header (saved in `<data dir>/presets/`, the CLI's folder), `⌘Y` the History sheet, the toolbar funnel adds filter chips, the folder button sets the import options
- The CLI: `cargo run -p namechanger-cli -- rename --preset <name|path> [--recursive] [--hidden] [--include-folders] [--kind image,audio] [--name text] [--regex re] [--min-size 10KB] [--taken-from 2024-09-01] [--sort name|modified|size|kind] [--all] [--json] [--apply] <paths>` prints old -> new with reasons and changes nothing without `--apply` (exit 1 on conflicts). Also `presets list|show|export|import`, `history`, `undo [<id>]`, `redo`, `scan-dates <paths>`. Applying commands take `--recover rollback|finish` for an interrupted apply, else they ask on a terminal or exit 1. `NAMECHANGER_DATA_DIR` points it at a scratch data dir; try it on `.demo/demo/`
- Crash test: `NAMECHANGER_CRASH_AFTER=<steps>` in a debug build (or with `NAMECHANGER_CONTROL=1`) makes the next Rename exit the app after that many steps, as a crash would; the next launch with the same `NAMECHANGER_DATA_DIR` shows the recovery sheet. Run it on a copy of the demo tree
- Control socket: `NAMECHANGER_CONTROL=1` makes the app listen on `$TMPDIR/namechanger-<pid>.sock` (or `/tmp/namechanger-<uid>-<pid>.sock` when that path exceeds the 104-byte socket address; the app prints the path it uses), one JSON request per line: `windows`, `dispatch` (an action name such as `file_list::SelectNext`, `app::Apply`, `app::ThemeLight`, `app::LanguageGerman`, `rule_editor::AddRule`, `presets::TogglePresets`, `app::OpenHistory`, `app::MakeUnique`, `app::RecoverRollback`, `app::RecoverFinish`, `app::ToggleSubfolders`, `filters::KindImages`, `filters::AddSize`), `type`, `keys` (keystrokes with modifiers such as `alt-up` or `cmd-k`, each pressed and released), `mouse` (one `down`, `move` with the button held, `up`, or `hover` with no button, at a point in content coordinates; send a drag as several requests), `state` (the rule list as preset TOML, every new name with its path, rule errors, the rule rows, the filter chips, the presets popover's rows, the activity line, the open sheet and the next undo and redo step), `resize` (content size in points), `screenshot` (one window, by id, to an absolute PNG path). See `crates/namechanger-app/src/control.rs`. Keyboard focus starts on the window; type `\t` until the action you need is available. `NAMECHANGER_TIMING=1` prints the first-frame time and, per rule edit, the preview, compose, keystroke-to-paint and render-to-paint (`frame_ms`) times on stderr

## Gotchas

One line for each trap that cost an agent time and that no config reveals.

- gpui is the crates.io `gpui-pre` snapshot that gpui-component pins. Adding gpui from Zed git builds a second, incompatible gpui.
- gpui needs the `font-kit` feature, otherwise no text renders (learned in Shot Studio).
- In a worktree, set `CARGO_TARGET_DIR=$HOME/.cache/namechanger-target`. `git worktree remove` deletes ignored files, so a `.demo/` tree inside a worktree is lost.
- jiff is 1.0: `Zoned` is now `ZonedDateTime` and `Timestamp::to_zoned` is `to_zoned_datetime`. Examples written for jiff 0.2 don't compile.
- Preset parsing deserializes each row from toml's spanned `DeTable`, because serde's internally tagged enums and `flatten` lose key spans and let unknown keys through. Keep new kinds in the dispatch in `preset.rs`.
- Cargo warns about unused dependencies for crates the scaffold declares ahead of use (the inter-crate deps). The warnings are cargo's, clippy `-D warnings` ignores them, and they go away as milestones use the crates.
- `cargo xtask bench` runs a debug build through the alias and says so; numbers only count from `cargo run --release -p xtask -- bench`.
- `namechanger_fs::import` hands batches over in no particular order (parallel walk). Sort the list after importing, and keep the `seen` set in step when rows are removed or renamed, or a re-import skips or doubles them.
- Serializer numbers follow the slice given to `Composer::compose`, so pass only the rows the filter shows. Filtered-out rows still belong in the `Folder` entries, or a rename onto one of them is missed.
- lofty 0.25.5 does not compile with `default-features = false` (its ID3 code names the compression error unconditionally), so it keeps flate2.
- `namechanger-meta` returns raw numbers (aperture `2.8`, shutter `0.004` s). Core formats `f2.8`, `1-250`, `35mm` where it evaluates parts; don't format in meta.
- `gpui_component::init` lists every installed font (over 100 ms of startup) unless the theme already names its families. `theme::init` installs a theme naming Geist before calling it; keep that order.
- On macOS, RSS includes about 80 MB of shared system framework pages that any AppKit window maps. Compare memory by physical footprint (`vmmap --summary <pid>`), see the milestone 02 evidence.
- `Item::modified` must hold the full `st_mtime` with nanoseconds (`Timestamp::new(mtime, mtime_nsec)` or `Timestamp::try_from(metadata.modified())`). Apply compares it exactly, so a rounded value stops every apply with "changed since the preview".
- Tests and scripts that apply must pass their own data dir to `Journal::open` or set `NAMECHANGER_DATA_DIR`, or they write into the real history.
- gpui throttles frames in an inactive window. Activate the window before measuring frame times.
- A new string goes into `locales/en.toml` and `locales/de.toml` in the same change; use it as `i18n::t(cx, Key::YourKey)`. A key no view uses is a dead-code warning, so remove strings with their last use.
- Worktrees that change the same crates differently must not share `CARGO_TARGET_DIR`: cargo hashes workspace members by their path relative to the workspace root, so two worktrees reuse each other's artifacts and one builds against the other's source (seen as errors about code that is not in the tree). Give such a worktree its own target dir.
- The app keeps the batch in step with the disk after undo, redo and recovery by looking items up by `dev` and `ino` in their folder (`batch::find_moves`), shallow first so files in a renamed folder follow it. The journal's steps are not read.
- `settings.toml` holds the app's keys and the naming keys the CLI reads too (`namechanger_fs::NamingSettings`, flattened into the app's `Settings`). A naming key belongs in `NamingSettings`, or the CLI gives other names than the app.
- Control socket `mouse` points are window content coordinates; a `screenshot` PNG also holds the title bar (32 pt), so subtract it from coordinates read off a screenshot.
- macOS runs a background app's main thread slower: keystroke timings taken while another app is frontmost come out about twice as high. Bring the app forward before each keystroke (`osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is <pid>) to true'`) and check it stayed in front.
- `Settings::save` writes `<data dir>/settings.toml`. Scripted app runs that switch theme or language through the control socket change it too, so give them their own `NAMECHANGER_DATA_DIR`.

## Writing

Plain words, sentence case headings, straight quotes, no em dashes. Gitmoji commits with a lowercase plain-language subject, for example `✨ number files per folder with their own padding`.

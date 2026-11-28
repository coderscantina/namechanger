# Changelog

All notable changes to NameChanger are documented here.
Commits follow the [Gitmoji](https://gitmoji.dev/) convention, releases use CalVer `YY.M.D`.

## 26.11.28

The first release. NameChanger builds each new name from a rule list that reads like the name, shows every new name before anything moves, and can undo any rename, even after a crash.

- ✨ Build names from parts: text, the original name, dates, numbers, EXIF, audio tags, PDF info, file fields, hashes, Smart Extract and folder names
- ✨ Change any part on its own or the whole name: find and replace, regular expressions, insert, move, change case, truncate, remove characters, reformat dates and make unique
- ✨ See every new name live as you type, with the changed span tinted and conflicts named before you press Rename
- ✨ Rename safely: exclusive renames, swaps and cycles through temp names, a journal that survives a crash, and undo and redo from History, also after a restart
- ✨ Save rules as presets and share them as versioned TOML files with the CLI
- ✨ Import folders with every subfolder, filter by kind, name, size, pattern and date taken, and sort naturally or by hand
- ✨ Use the `namechanger` command for the same presets from a terminal: dry run by default, `--apply`, `--json`, history, undo and redo
- ✨ Open files and folders from Finder's "Open with", the Dock and the "Rename with NameChanger" service
- 🌐 English and German
- 💄 Dark and light themes with six accents, keyboard control throughout and reduce motion honored
- 📦 A signed and notarized DMG and a Homebrew cask for macOS 26 on Apple Silicon, a tarball and an AppImage for Linux x64 and arm64

### Features

- ✨ generate deterministic fixture trees with real metadata
- ✨ read exif, audio, pdf and file metadata and hash files with a shared cache
- ✨ add the gpui spike: virtual file list, draggable rule rows and a control socket
- ✨ compose names, scan dates and plan renames in core
- ✨ import folders in parallel batches, filter and sort the list
- ✨ apply plans with exclusive renames, a journal, undo, redo and crash recovery
- ✨ add the namechanger command: rename, presets, history, undo, redo and scan-dates
- ✨ open the real window with import, live preview, inspector and apply
- ✨ give file kinds a readable, localized name
- ✨ edit every part and change in the rule list
- ✨ output the readable kind name and keep the identifier as its own field
- ✨ add presets, rename undo and history, recovery, filters and import options to the app
- ✨ say how far an interrupted rename got and redo a given undo
- ✨ read the apple creation date of movies before the mvhd time

### Fixes

- 🐛 replace cached metadata of a changed file and clear it on re-import
- 🐛 keep dates out of the smart extract version pattern
- 🐛 fall back to /tmp when the control socket path is too long
- 🐛 build the fs crate and its tests cleanly on linux
- 🐛 build the control socket on linux without a redundant cast

### Performance

- ⚡️ benchmark 10k and 100k name-only compositions
- ⚡ free old previews off the main thread and time the compose per keystroke
- ⚡ measure every briefing target in cargo xtask bench

### Interface

- 💄 show the chosen settings as the strongest ink, the others muted
- 💄 polish the app for 1.0: popover highlights, token reference, focus and result line

### Other changes

- 📝 add kickoff doc set for the namechanger rewrite
- 🏗️ scaffold the workspace and the core contract types
- 📌 record the gpui revision and every crate pin in the manifest
- 👷 run checks on macos and linux and add the community files
- 📝 fill in checks, demo and gotchas, add the milestone 01 evidence
- 📝 add the milestone 04 evidence and the metadata checks and gotchas
- 📝 record the milestone 02 spike numbers and the go verdict
- 📝 add the milestone 03 evidence with benchmark numbers
- 📝 add the milestone 06 evidence with import timings
- 📝 add the milestone 05 evidence with crash log and apply timings
- 🔧 check the app's locale catalogs with cargo xtask locales
- 📝 record the milestone 08 design pick, evidence and app demo
- 📦 package the app for macOS and Linux and open paths from the system
- 📝 record the rule editor evidence, design rules and demo lines
- 📝 fix the reformat date example in the rule editor brief
- 📝 record the presets, history and recovery evidence, design rules and demo lines
- ♻️ share one preset store and the naming settings between app and cli
- 📝 record the library polish evidence
- 📝 correct the library polish evidence
- 📝 record the polish pass, its design rules and the timing gotchas
- 👷 cut releases with release.sh and build them in the release workflow
- 📝 write the public readme with dark screenshots and the 1.0 changelog notes
- 🔧 name the benched app relative to the workspace
- 📝 record the release gate evidence: bench, end-to-end run and what is still open
- 📝 record milestone status, open decisions and handover after the 1.0 build
- 🔧 tag releases as plain vYY.M.D
- ✅ replace the file atomically in the undo test so ext4 can't reuse its inode
- 📝 point the docs at the meta-bench example


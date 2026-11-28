# Changelog

All notable changes to NameChanger are documented here.
Commits follow the [Gitmoji](https://gitmoji.dev/) convention, releases use CalVer `YY.M.D`.

## Unreleased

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

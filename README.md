<div align="center">

# NameChanger

**Rename hundreds of files at once with a rule list that reads like the name it builds.**

An open-source batch file renamer for macOS and Linux, written in Rust with gpui. Build a name from parts (text, the original name, dates, counters, EXIF, audio tags, PDF info, hashes, folder names), change any part on its own, see every new name before anything moves, and undo any rename, even after a crash. The `namechanger` CLI applies the same presets from a terminal. Everything runs locally, with no network access.

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/coderscantina/namechanger?display_name=tag)](https://github.com/coderscantina/namechanger/releases/latest)
[![Platforms](https://img.shields.io/badge/platforms-macOS%2026%2B%20%7C%20Linux-lightgrey)](#install)
[![CI](https://github.com/coderscantina/namechanger/actions/workflows/ci.yml/badge.svg)](https://github.com/coderscantina/namechanger/actions/workflows/ci.yml)

[Install](#install) · [CLI](#the-namechanger-command) · [Build from source](#build-from-source) · [Contributing](CONTRIBUTING.md)

</div>

![NameChanger in dark mode: a music folder renamed to "Artist - 07 Title" by a rule list of Artist, Track, Title and Remove accents, with every new name shown before anything moves](docs/assets/music.png)

> [!IMPORTANT]
> This project is independent of and not affiliated with, endorsed by or connected to MRR Software or its NameChanger app. It is a new program written from scratch, with no code or assets from the original.

## The list reads like the name

Each rule row is a piece of the new name, in the order it appears: `Artist`, `" - "`, `Track, 2 digits`, `" "`, `Title`. A change sits under the part it changes, or under Whole name to change everything. Read the list top to bottom and you have read the name.

- **Parts**: text, the original name, dates (taken, created, modified, added, today), numbers per list or per folder, EXIF, audio tags, PDF info, file size and kind, checksums, Smart Extract (episode codes, versions, dates, or a pattern picked from an example) and folder names.
- **Changes**: find and replace, regular expressions, insert, move, change case, truncate, remove accents, brackets, punctuation or spaces, reformat dates (it scans the names and asks when `09.01.2024` could be either), and make unique.
- **Every new name before anything moves**: the list shows old and new name side by side with the changed span tinted, updated as you type, and names conflicts in words before you press Rename.
- **Safe renames**: no file is ever overwritten. Swaps and cycles go through temp names, and every rename is written to a journal first, so History can undo it after a restart and an interrupted rename can be rolled back or finished on the next launch.
- **Presets** are small TOML files that the app and the CLI share.
- **Filters** by kind, name, size, pattern and date taken, and natural or manual sort.
- **Offline**: nothing in NameChanger opens a network connection.

![The Number part's editor open: per folder, 3 digits, beside the photos it numbers](docs/assets/photos.png)

![History after a rename, with Undo](docs/assets/history.png)

## Install

### macOS

macOS 26 or newer on Apple Silicon. With [Homebrew](https://brew.sh):

```sh
brew install --cask coderscantina/tap/namechanger
```

The cask also puts the `namechanger` command on your `PATH`. Or download `NameChanger-<version>.dmg` from the [latest release](https://github.com/coderscantina/namechanger/releases/latest), drag NameChanger to Applications, and link the command yourself:

```sh
ln -s /Applications/NameChanger.app/Contents/MacOS/namechanger /usr/local/bin/namechanger
```

Open files and folders with NameChanger from Finder's "Open With", by dropping them on the Dock icon, or with Services > "Rename with NameChanger".

### Linux

x64 and arm64, Wayland or X11. From the [latest release](https://github.com/coderscantina/namechanger/releases/latest):

- `NameChanger-<version>-<arch>.AppImage`: `chmod +x` it and run it.
- `namechanger-<version>-linux-<arch>.tar.gz`: unpack it into a prefix, for example `tar -xzf namechanger-*.tar.gz --strip-components=1 -C ~/.local`. It holds `bin/namechanger-app` (the window), `bin/namechanger` (the command), the desktop file and the icons.

Both use the system's Wayland or X11, Vulkan and fontconfig libraries.

## The namechanger command

The CLI applies the same presets as the app, from the same data dir, and shares its history. It changes nothing without `--apply`.

```sh
namechanger presets list
namechanger rename --preset "Photos by date" --recursive --kind image ~/Pictures/Trip
namechanger rename --preset "Photos by date" --recursive --kind image --apply ~/Pictures/Trip
namechanger history
namechanger undo
```

- `rename` prints `old -> new` with the reason for every warning and conflict, and exits 1 when anything conflicts. Filters: `--kind`, `--name`, `--regex`, `--min-size`, `--taken-from`, and more; `--sort name|modified|size|kind` decides the numbers. `--json` prints one object per row and a summary.
- `presets list|show|export|import` manage the presets the app saves.
- `history`, `undo [<id>]` and `redo` work on the journal, including renames made in the app.
- `scan-dates <paths>` reports which date formats the names use.

`namechanger <command> --help` lists every option.

## Build from source

You need Rust (the version in `rust-toolchain.toml` installs itself through rustup). On Linux, install the libraries gpui links, as listed in [the CI workflow](.github/workflows/ci.yml).

```sh
cargo run -p namechanger-app     # the window
cargo run -p namechanger-cli     # the namechanger command
cargo xtask fixtures demo        # sample files in .demo/demo/ to try it on
scripts/bundle.sh                # macOS: dist/NameChanger.app and the DMG
scripts/package-linux.sh         # Linux: the tarball and, with appimagetool, the AppImage
```

The [design docs](docs/README.md) explain how it is built and why.

## License

NameChanger is licensed under the [MIT license](LICENSE). Libraries and crates keep their own licenses.

## Acknowledgements

- The [Zed](https://zed.dev) team for gpui, and the [gpui-component](https://github.com/longbridge/gpui-component) authors
- The people behind the Rust libraries NameChanger is built on

---

<div align="center">
  <p>Maintained by <a href="https://github.com/badmike">badmike</a></p>
</div>

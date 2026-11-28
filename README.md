<div align="center">

# NameChanger

**Rename hundreds of files at once with a rule list that reads like the name it builds.**

An open-source batch file renamer for macOS and Linux, written in Rust with gpui. Build a name from parts (text, the original name, dates, counters, EXIF, audio tags, PDF info, hashes, folder names), change any part on its own, see every new name before anything moves, and undo any rename, even after a crash. The `namechanger` CLI applies the same presets from a terminal. Everything runs locally, with no network access.

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Status](https://img.shields.io/badge/status-in%20development-orange.svg)](docs/README.md)
[![Platforms](https://img.shields.io/badge/platforms-macOS%2026%2B%20%7C%20Linux-lightgrey)](#build-from-source)
[![CI](https://github.com/coderscantina/namechanger/actions/workflows/ci.yml/badge.svg)](https://github.com/coderscantina/namechanger/actions/workflows/ci.yml)

[Build from source](#build-from-source) · [Contributing](CONTRIBUTING.md) · [Design docs](docs/README.md)

</div>

> [!NOTE]
> NameChanger is in development and has no release yet. The [milestones](docs/milestones/README.md) track what is built.

> [!IMPORTANT]
> This project is independent of and not affiliated with, endorsed by or connected to MRR Software or its NameChanger app. It is a new program written from scratch, with no code or assets from the original.

## Build from source

You need Rust (the version in `rust-toolchain.toml` installs itself through rustup). On Linux, install the libraries gpui links, as listed in [the CI workflow](.github/workflows/ci.yml).

```sh
cargo run -p namechanger-app     # the window
cargo run -p namechanger-cli     # the namechanger command
cargo xtask fixtures demo        # sample files in .demo/demo/ to try it on
```

## License

NameChanger is licensed under the [MIT license](LICENSE). Libraries and crates keep their own licenses.

## Acknowledgements

- The [Zed](https://zed.dev) team for gpui, and the [gpui-component](https://github.com/longbridge/gpui-component) authors
- The people behind the Rust libraries NameChanger is built on

---

<div align="center">
  <p>Maintained by <a href="https://github.com/badmike">badmike</a></p>
</div>

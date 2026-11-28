# Milestone 01: Contracts, fixtures and workspace

## Outcome

The workspace builds and passes its checks on CI for macOS and Linux, the core types for rule lists, presets and the journal exist with round-trip tests, and any agent can generate the correctness fixtures, the demo tree and the 100k-file workload with one command. Every later milestone builds on this.

## Dependencies and ownership

No dependencies. Release owns the root `Cargo.toml`, `.github/`, `scripts/`, `sources/manifest.json`, `crates/xtask` and the community files. Core owns `crates/namechanger-core` types and `fixtures/presets/`.

## Work

1. Scaffold the cargo workspace with every crate from the [architecture](../technical-briefing.md#architecture) as an empty library or binary: edition 2024, `rust-version = "1.99"`, resolver 3, `[workspace.dependencies]`, MIT license metadata, `publish = false`, the release profile from the briefing. Product names (bundle id, data dir, CLI name) live in one constants module ([0010](../decisions/0010-keep-the-namechanger-name.md)).
2. Pin `gpui-pre`, `gpui-pre-platform` and `gpui-component` exactly ([0003](../decisions/0003-gpui-pre-and-gpui-component.md)), plus `jiff`, `regex`, `unicode-normalization`, `unicode-segmentation`, `serde`, `toml`, `clap`. Record name, Zed revision, license and purpose of each in `sources/manifest.json`.
3. Implement the rule list types in `namechanger-core` with serde, the TOML load and save of the [preset format](../contracts/preset-format.md) with line-numbered errors for unknown keys, and the schema migration hook. Commit `fixtures/presets/schema-1.toml` covering every part and change kind.
4. Implement the journal line types from the [rename plan contract](../contracts/rename-plan.md#journal) with round-trip tests.
5. Add `cargo xtask fixtures` writing, outside Git: the correctness set (NFC and NFD names, case-only targets, swaps and a three-file cycle, packages, hidden files, double extensions, nested folders, dates in many formats including ambiguous ones), the `.demo/` tree (JPEGs with real EXIF, MP3 and FLAC with tags, PDFs with info, messy download names) and the 100k-file set. Deterministic: same commit, same checksums ([0009](../decisions/0009-generated-fixtures-only.md)).
6. Add CI on `macos-latest` and `ubuntu-latest`: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Actions pinned by SHA, `Swatinem/rust-cache` saved from main only, docs-only changes skipped, monthly grouped dependabot that ignores gpui crates.
7. Add the community files following the b10cks set: LICENSE (MIT), README stub stating independence from MRR Software, CONTRIBUTING (gitmoji, AI-assistance disclosure), CODE_OF_CONDUCT, SECURITY, CHANGELOG, `.editorconfig`, PR template and issue forms.

## Acceptance criteria

- A clean checkout passes all three checks locally and on both CI runners.
- `schema-1.toml` loads, saves byte-identical, and a preset with a typo reports the right line.
- Running the fixture generator twice yields identical checksums for every set.
- The manifest pins every reference by revision.

## Evidence and handoff

Report in `docs/evidence/m01-contracts-and-fixtures.md`: commit, generator runtime per set, checksums, CI run links. Fill in the Checks and Demo sections of `AGENTS.md`. Consumed by every later milestone, first by 02, 03 and 04.

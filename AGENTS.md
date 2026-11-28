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

Once milestone 01 scaffolds the workspace, run the checks for the paths you changed:

- Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- Fixtures and locales: the generator and drift check commands milestone 01 and 08 add.

Documentation names a command only after the code adds it.

## Demo

Filled in once the app runs: build command, the generated `.demo/` tree, how to drive a window for screenshots. The `demo` skill reads this section.

## Gotchas

One line for each trap that cost an agent time and that no config reveals.

- gpui is the crates.io `gpui-pre` snapshot that gpui-component pins. Adding gpui from Zed git builds a second, incompatible gpui.
- gpui needs the `font-kit` feature, otherwise no text renders (learned in Shot Studio).
- In a worktree, set `CARGO_TARGET_DIR=$HOME/.cache/namechanger-target`. `git worktree remove` deletes ignored files, so a `.demo/` tree inside a worktree is lost.

## Writing

Plain words, sentence case headings, straight quotes, no em dashes. Gitmoji commits with a lowercase plain-language subject, for example `✨ number files per folder with their own padding`.

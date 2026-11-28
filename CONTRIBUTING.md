# Contributing to NameChanger

Thank you for helping. Whether you fix a typo, report a rename that went wrong or ship a whole new rule, every contribution makes NameChanger better for everyone.

This guide gets you from zero to a merged pull request.

## Contents

- [Code of conduct](#code-of-conduct)
- [Ways to contribute](#ways-to-contribute)
- [Getting started](#getting-started)
- [Commit messages: gitmoji required](#commit-messages-gitmoji-required)
- [AI-assisted contributions](#ai-assisted-contributions)
- [Pull request process](#pull-request-process)
- [Code style](#code-style)
- [Reporting bugs](#reporting-bugs)
- [Suggesting features](#suggesting-features)

## Code of conduct

Be kind, patient and constructive. The full text lives in [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Report violations to [hello@coderscantina.com](mailto:hello@coderscantina.com).

## Ways to contribute

You don't have to write code to help:

- **Report a bug**: a rename someone can reproduce saves hours
- **Improve docs**: fix what confused you
- **Translate**: NameChanger ships in English and German, written together
- **Review pull requests**: fresh eyes catch what the author missed
- **Write code**: fixes, rules, performance, tests

## Getting started

### 1. Fork and clone

```sh
git clone https://github.com/<your-username>/namechanger.git
cd namechanger
```

### 2. Install the toolchain

rustup installs the Rust version pinned in `rust-toolchain.toml` on the first `cargo` command. On Linux, install the libraries gpui links, listed in [the CI workflow](.github/workflows/ci.yml).

### 3. Generate test files

Tests and demos only use generated files, never your own:

```sh
cargo xtask fixtures
```

[fixtures/README.md](fixtures/README.md) explains the sets.

### 4. Run the checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 5. Create a branch

Use a short, descriptive name, for example `fix/serializer-padding` or `feat/smart-extract-isbn`. Prefixes: `feat/`, `fix/`, `docs/`, `refactor/`, `test/`, `chore/`.

Read [docs/README.md](docs/README.md) before a larger change. The [contracts](docs/contracts/) define the rule model, the preset format and the journal.

## Commit messages: gitmoji required

Every commit starts with one [gitmoji](https://gitmoji.dev/) and a short, lowercase, plain-language subject in the imperative.

```
<emoji> <short description>

[optional body: why, not what]

[optional footer: closes #issue, co-authors]
```

- Exactly one gitmoji per subject
- Imperative, present tense: "add", not "added"
- Subject under 72 characters
- A blank line between subject and body

| Emoji | Use for |
| --- | --- |
| ✨ | New feature |
| 🐛 | Bug fix |
| 📝 | Documentation |
| ♻️ | Refactoring |
| ⚡️ | Performance |
| 🔒 | Security fix |
| 🧪 | Tests |
| 🏗️ | Architecture |
| 🌐 | Translations |
| 🔧 | Config and tooling |
| 👷 | CI |
| 💄 | UI and style |
| 🚸 | UX |
| 🔥 | Removing code |
| ⬆️ | Dependency upgrade |

Examples:

```
✨ number files per folder with their own padding
```

```
🐛 keep the extension of packages when the suffix is not an extension

Closes #42
```

## AI-assisted contributions

AI-assisted contributions are welcome. Using Claude, Copilot, Cursor or similar tools for code, tests or docs is fine. Be open about it.

### What we ask

**1. Disclose AI usage in your pull request.** If an AI tool meaningfully shaped any part of the change, say so in one line:

```
> AI assistance: Claude drafted the Smart Extract inference, I reviewed and rewrote the tests.
```

Autocomplete and one-line suggestions don't need a note. If you'd credit a human pair programmer, credit the AI.

**2. Understand what you submit.** You are responsible for the code, not the model. Be ready to explain what it does, why it is correct and how you tested it.

**3. Review AI output before submitting.** Generated code often looks right and hides subtle bugs. A renamer that gets it wrong renames real files. Read the diff and run the checks.

**4. No hallucinated dependencies.** Check that every crate, function and API exists at the version in `Cargo.lock`.

## Pull request process

1. Open a draft early if you want feedback
2. Fill in the pull request template: what changed and why
3. Link issues with `Closes #123`
4. Keep it focused: one logical change per pull request
5. Answer review comments
6. Fold "fix typo" commits into the commit they fix before merge

A pull request is ready to merge when CI passes, a maintainer approved it and the conversations are resolved.

## Code style

- `cargo fmt` and `cargo clippy -- -D warnings` must pass
- Libraries return typed errors (thiserror). No `unwrap` on a path that can fail at runtime
- `namechanger-core` stays pure: no file or network access. The app and the CLI never compose names themselves, they call core
- Comments explain why, not what
- No network code. A dependency that pulls in an HTTP client is refused
- Tests only rename files inside temp dirs or `.demo/`

## Reporting bugs

A good report lets someone reproduce the problem without guessing:

- NameChanger version or commit
- Platform: macOS version, or Linux distribution and desktop
- The rule list (save it as a preset and attach it) and a few example file names
- Expected and actual names
- Any error message

Open a [bug report](https://github.com/coderscantina/namechanger/issues/new/choose).

## Suggesting features

Check existing issues first. A good request explains the problem you want solved, who benefits, and whether you'd help build it. Open a [feature request](https://github.com/coderscantina/namechanger/issues/new/choose).

## Questions?

If you're unsure about scope or approach, ask in an issue before you write code. We'd rather answer a question up front than ask for a rewrite.

---

<div align="center">
  <p>Maintained by <a href="https://github.com/badmike">badmike</a></p>
</div>

# 0003: gpui-pre snapshot with gpui-component, gated by a spike

Status: Adopted by Mike on 2026-11-28

## Problem

The app needs a GPU UI that stays small and fast on macOS and Linux, with ready widgets for inputs, menus and popovers.

## Constraints

- gpui-component 0.11 pins `gpui-pre =0.3.14` exactly, a weekly crates.io snapshot of Zed main.
- Adding gpui from Zed git builds a second, incompatible gpui (Shot Studio hit this).

## Choice

Pin `gpui-pre =0.3.14`, `gpui-pre-platform =0.3.14` and `gpui-component =0.11.0`, and bump them together, deliberately, with the Cargo.lock entry. Milestone 02 is a go/no-go spike: a 100k-row virtual list, drag-reorder and drag-nest of rows, a Linux window on Wayland and X11, the release binary size and idle memory.

Mike first asked for Zed git main. After learning that rules out gpui-component, he chose the snapshot pair.

## Rejected alternatives

- Zed git with raw gpui: every control hand-built.
- Zed git with a patched gpui-component: breaks on every bump.

## Consequences

gpui lags Zed main by about a week. Dependabot skips gpui crates; bumps are manual.

## Affected contracts

None. Workspace `Cargo.toml` and [sources/manifest.json](../../sources/manifest.json).

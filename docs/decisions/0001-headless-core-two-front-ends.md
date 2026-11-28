# 0001: Headless core with the app and the CLI as front ends

Status: Adopted by Mike on 2026-11-28

## Problem

The app and the CLI must produce identical names from the same preset, and a 10k-file preview has to recompute within a frame.

## Constraints

- A CLI ships in 1.0 and shares presets and the journal with the app.
- Preview speed depends on rules being cheap, side-effect free functions.

## Choice

`namechanger-core` holds the rule model, composition, validation and plan building as pure functions with no IO. `namechanger-meta` reads metadata behind a trait core defines, `namechanger-fs` does every filesystem effect. `namechanger-app` and `namechanger-cli` are thin front ends that call the same functions. Copied from Shot Studio's 0001.

## Rejected alternatives

- Logic inside the app with a CLI added later: two implementations drift.
- An app-only first release: Mike chose the CLI for 1.0.

## Consequences

Core is tested without a filesystem. The CLI doubles as the integration harness for core, meta and fs. The app never composes a name itself.

## Affected contracts

[Rule model](../contracts/rule-model.md), [rename plan](../contracts/rename-plan.md).

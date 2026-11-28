# 0006: Presets are versioned TOML, no legacy import

Status: Adopted by Mike on 2026-11-28

## Problem

"Presets from version 2 come along" needs a format that later versions keep reading. NameChanger 3.4.4 has no presets and no documented settings format to import.

## Constraints

- Readable and diffable, shared by app and CLI, embedded in journal headers.

## Choice

TOML with a required `schema` number, step-by-step migrations in core and a fixture per schema version that must keep loading. No import from NameChanger 2.x or 3.x.

## Rejected alternatives

- Reverse-engineering NameChanger's preference plists: nothing preset-like to import.
- JSON: worse to hand-edit.

## Consequences

Every format change is a schema bump with a migration and a fixture.

## Affected contracts

[Preset format](../contracts/preset-format.md).

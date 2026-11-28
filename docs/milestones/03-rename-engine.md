# Milestone 03: Rename engine

## Outcome

`namechanger-core` turns any 1.0 rule list and a batch of items into new names, statuses and a conflict-checked plan, as pure functions fast enough for a live 10k-file preview.

## Dependencies and ownership

Requires 01. Core owns `crates/namechanger-core` and `docs/contracts/rule-model.md`, `docs/contracts/rename-plan.md` (plan building and conflicts only).

## Work

1. Composition: parts, nested changes, Whole name, Extension, enabled flags, extension splitting with the double-extension list ([rule model](../contracts/rule-model.md)).
2. Every part that needs no file IO: Text, Original Name, Date from supplied timestamps, Serializer with list and folder scope, Smart Extract built-in patterns, Path Component, Extension. Metadata and hash parts read through the `MetadataSource` trait with a test double.
3. Every change: Find & Replace, Regex, Insert, Move, Text Transform, Truncate, Remove Characters, Date as Reformat Date. Grapheme-based indices.
4. The date format token language and the Reformat Date scan with counts and ambiguity resolution.
5. Smart Extract pick-by-example inference with its test table.
6. The required-fields function: which metadata fields a list needs.
7. Name validation per platform and conflict detection over supplied volume facts, Make unique, and plan ordering with cycle breaking and case-only hops ([rename plan](../contracts/rename-plan.md)).
8. A benchmark in `xtask`: compose 10k and 100k names for a name-only list.

## Acceptance criteria

- Every composition example in the rule model contract passes as a test.
- Each part and change has table tests for its parameters, including Unicode (NFD input, combining marks, emoji).
- The scan reports the right formats and counts on the dated correctness fixtures and resolves the ambiguous group.
- Plans for swaps, a three-file cycle, case-only renames and nested folders order correctly; collisions on case-insensitive volumes are detected and not on case-sensitive ones.
- 10k name-only compositions take at most 8 ms on the floor machine, half the frame budget.

## Evidence and handoff

Report in `docs/evidence/m03-rename-engine.md` with benchmark numbers. Consumed by 05, 07, 08 and 09.

# 0005: Conflicts block Apply, renames never overwrite

Status: Adopted by Mike on 2026-11-28

## Problem

Batch renames collide with each other, with existing files and with platform name rules, and naive ordering breaks swaps, cycles and case-only renames.

## Constraints

- Thousands of files, so the user must see the problem rows, not a failure dialog after the fact.
- Never lose a file.

## Choice

Conflicts are flagged inline with a reason and disable Apply. One-click Make unique adds a counter to clashing names as a visible Whole name rule. The planner orders steps, breaks cycles through temp names, always hops case-only renames through a temp name, and every step is an exclusive rename.

## Rejected alternatives

- Skipping conflicting rows: a partial result the user didn't preview.
- Silent auto-suffix: names the user didn't choose.

## Consequences

Core needs volume facts (case sensitivity, normalization) from fs to compare names. Apply can still stop on a race; the journal handles it.

## Affected contracts

[Rename plan](../contracts/rename-plan.md).

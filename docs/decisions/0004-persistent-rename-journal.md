# 0004: A persistent journal backs undo, redo and crash recovery

Status: Adopted by Mike on 2026-11-28

## Problem

Undo must put back the old names and the rules, across restarts, and a crash halfway through 10k renames must not leave files stranded under temp names.

## Constraints

- App and CLI share history.
- Apply of 10k renames within 2 s.

## Choice

Each apply writes a JSON lines journal before the first rename (header with the rule list, every planned step), appends a line per completed step and a footer. Undo and redo are journal entries of their own. An entry without a footer triggers recovery. The newest 100 entries are kept.

## Rejected alternatives

- In-memory undo for the session: lost on quit or crash.

## Consequences

One fsync for the plan and one at the end keeps the 2 s target; per-step lines are buffered and flushed every 256 steps and at stop. Recovery replays from the last flushed line and checks file identity for the rest.

## Affected contracts

[Rename plan](../contracts/rename-plan.md#journal).

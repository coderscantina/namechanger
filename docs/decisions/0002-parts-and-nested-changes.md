# 0002: The rule list is a list of name parts with nested changes

Status: Adopted by Mike on 2026-11-28

## Problem

NameChanger 3.4.4 applies one rename mode per pass. Stacked rule lists in other renamers read as a pipeline, so users can't see where each piece of the name comes from.

## Constraints

- "The list reads like the name": what stands above Original Name comes before it, what stands below comes after.
- A change under a part alters that part alone.

## Choice

Two kinds of rows: parts that produce text and changes that transform it. Parts concatenate in list order. Changes nest under a part and see only its text. A Whole name section after the parts holds changes for the composed stem. Extension is a pinned last part. There is no implicit separator; separators are Text parts.

## Rejected alternatives

- A flat pipeline of operations on the whole name: readable only by mentally running it.
- Disallowing top-level changes: "lowercase everything" would need one change per part.

## Consequences

The editor needs drag to reorder and drag to nest. Composition order is fully defined by the list, so presets are self-explanatory.

## Affected contracts

[Rule model](../contracts/rule-model.md), [preset format](../contracts/preset-format.md).

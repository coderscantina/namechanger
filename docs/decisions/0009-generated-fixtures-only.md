# 0009: Tests and demos use generated file trees only

Status: Adopted by Mike on 2026-11-28

## Problem

Correctness, capacity and demos need files with real EXIF, audio tags and PDF metadata, messy names and edge cases, without personal files.

## Choice

`cargo xtask fixtures` writes deterministic trees outside Git: a small correctness set (unicode NFC and NFD names, case-only targets, swaps and cycles, packages, hidden files, double extensions, folders inside folders), a demo tree in `.demo/` with realistic photos, music and scans, and a 100k-file capacity set. Same commit, same checksums. Only small fixtures like presets per schema version are committed.

## Rejected alternatives

- Copies of Mike's folders: personal data and not reproducible.

## Consequences

The generator has to write valid JPEG EXIF, ID3/FLAC tags and PDF info itself or through pinned crates.

## Affected contracts

None.

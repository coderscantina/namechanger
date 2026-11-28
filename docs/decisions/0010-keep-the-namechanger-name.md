# 0010: Keep the name NameChanger

Status: Adopted by Mike on 2026-11-28

## Problem

NameChanger is the name of MRR Software's app. An open-source app of the same name on GitHub and Homebrew may draw a trademark complaint.

## Choice

Mike keeps the name. Repo `coderscantina/namechanger`, bundle id `com.coderscantina.namechanger`, CLI `namechanger`, crates prefixed `namechanger-`. The README states that the project is independent of MRR Software.

## Rejected alternatives

Label, Batch, Alias, m0niker.

## Consequences

A complaint would force a rename of repo, bundle id, cask and data dir. Keeping those names in one place in the workspace (`Cargo.toml` metadata and one constants module) keeps that cheap.

## Affected contracts

None.

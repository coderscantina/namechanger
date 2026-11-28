# 0008: No network in 1.0, Object Recognition and Location deferred

Status: Adopted by Mike on 2026-11-28

## Problem

Object Recognition needs an ML model and Location needs geodata or a geocoding service. Both cost bundle size or send data off the machine.

## Constraints

- DMG at most 12 MB, idle memory at most 60 MB.
- Nothing about the user's files leaves the machine.

## Choice

1.0 ships without both rules and without any network code: no telemetry, no update check. Both rules get their own milestone after 1.0.

## Rejected alternatives

- Apple Vision and Core Location now: macOS only, and reverse geocoding calls Apple's servers.
- Bundled ONNX classifier and GeoNames table: 15 to 30 MB.

## Consequences

A dependency that brings an HTTP client is rejected. The 1.1 design has to restate the privacy rule for Location.

## Affected contracts

[Rule model](../contracts/rule-model.md) lists only 1.0 parts.

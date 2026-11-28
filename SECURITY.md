# Security policy

NameChanger renames files on your disk. We treat anything that could rename, overwrite or delete a file the user did not choose, read file contents beyond what a rule needs, or send data off the machine as a security issue.

## Supported versions

Security fixes go into the latest release. Older releases do not get backported fixes, so please stay on the latest one.

| Release | Status |
| --- | --- |
| Latest | Supported |
| Older | Not supported |

## Reporting a vulnerability

**Do not open a public GitHub issue for an unpatched vulnerability.**

Report it through one of these channels, in order of preference:

1. **GitHub Security Advisories**: [submit a private advisory](../../security/advisories/new).
2. **Email**: `security@coderscantina.com`, subject line `NameChanger security report`.

Please include as much of this as you can:

- NameChanger version (release tag or commit)
- Platform: macOS version, or Linux distribution, desktop and Wayland or X11
- Affected component (app, CLI, presets, journal, undo, metadata readers)
- Steps to reproduce or a proof of concept
- Impact: which files or data are at risk

## Response expectations

- Acknowledgement within **72 hours**.
- A status update within **14 calendar days** if a fix is not ready yet.
- Public disclosure is coordinated once a fix is released.
- Reporters are credited in the advisory and release notes, with their consent.

## What we consider a security issue

- A rename that overwrites or replaces an existing file
- A rename, undo or recovery that touches files outside the batch the user chose
- Path traversal through presets, journal files or CLI arguments
- A crafted file (image, audio, PDF) that makes a metadata reader crash, hang or read outside the file
- Journal or preset handling that loses the data needed to undo a rename
- Any network access, telemetry or data leaving the machine
- Release or package integrity issues (tampered downloads, signing)

## What usually does not qualify

- A rename result you did not expect from rules you wrote; that is a bug report
- Cosmetic UI defects
- Performance issues without a security impact

If you are unsure, report privately first. We'd rather triage a non-issue than miss a real one.

## Summary

<!-- What does this change, and why? Describe the intent, not just the diff. -->

## Linked issue

<!-- Closes #123 / Relates to #456, or "none" for small standalone fixes. -->

## How was this tested?

<!-- Checks run, tests added, fixture sets used, edge cases considered. -->

## AI assistance

<!-- If an AI tool meaningfully shaped any part of this change, say so in one line.
     If you'd credit a human pair programmer, credit the AI.
     Example:
     > AI assistance: Claude drafted the Smart Extract inference, I reviewed and rewrote the tests.
     Autocomplete and one-line suggestions don't need a note. -->

## Checklist

- [ ] Commits follow the [gitmoji format](https://github.com/coderscantina/namechanger/blob/main/CONTRIBUTING.md#commit-messages-gitmoji-required)
- [ ] `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass
- [ ] `cargo test --workspace` passes, and new behavior is covered where it makes sense
- [ ] New strings land in English and German
- [ ] AI usage is disclosed above (or not applicable)
- [ ] I understand and can explain the code I'm submitting

# Milestone 02: gpui spike gate

## Outcome

A throwaway spike proves gpui-pre and gpui-component can carry NameChanger within the targets on both platforms, or shows Mike exactly where they fail before any UI work starts. Go or no-go.

## Dependencies and ownership

Requires 01. App owns `crates/namechanger-app` (spike code under `src/spike/`, removed or promoted at the end) and `docs/evidence/m02-gpui-spike-gate.md`.

## Work

1. A window with a virtualized list of 100k rows, each showing two file names with a tinted span, scrolling and arrow-key selection.
2. A rule list of 20 rows with drag to reorder, drag right to nest under another row and drag left to lift out, with neighbours animating.
3. A text input whose every keystroke recomputes the 100k second names with a trivial rule on the background executor, with generation numbers and dropped stale results.
4. The same binary on Linux under Wayland and X11.
5. Release build with the profile from the briefing: measure binary size, compressed DMG size, idle RSS, RSS with 10k and 100k rows, cold start to first frame. Try `panic = "abort"` and report its size effect.
6. A control socket (as in Shot Studio's `control.rs`) that can list windows, dispatch an action and screenshot, so later milestones capture evidence.

## Acceptance criteria

- Scrolling the 100k list and dragging rows hold 60 fps on the M1 Air floor machine, measured.
- Recompute of 10k rows with the trivial rule stays within 16 ms per keystroke.
- The release binary and DMG fit the [targets](../technical-briefing.md#targets), or the report names the crates that cost the difference.
- The window works on Wayland and X11, with screenshots.
- Verdict go or no-go written in the report. A no-go goes to Mike with alternatives.

## Evidence and handoff

Report in `docs/evidence/m02-gpui-spike-gate.md` with numbers per platform, screenshots in `evidence/m02/`. Consumed by 08 (list and drag patterns) and 11 (bundle numbers).

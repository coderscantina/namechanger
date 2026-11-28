# Milestone 02 evidence: gpui spike gate

## Verdict

**Go on macOS**, with one target to restate and Linux still open.

gpui-pre 0.3.14 and gpui-component 0.11.0 carry the list, the drag and the per-keystroke preview with a wide margin: frames hold the display rate while scrolling 100k rows and dragging, a 10k recompute takes 1.1 ms against a 16 ms budget, the binary is 15.4 MB against 25 MB and the DMG 7.1 MB against 12 MB, and the window draws its first frame in about 190 ms against 300 ms.

Two things go to Mike:

- **Idle memory as RSS cannot meet 60 MB on macOS, with any toolkit.** A bare AppKit window with a Metal device, written in Swift, has an RSS of 82 MB, because RSS counts the shared system framework pages every Cocoa process maps. NameChanger's empty window is 89 MB RSS but 30 MB physical footprint, the number Activity Monitor shows. Recommendation: restate the memory targets as physical footprint (`vmmap --summary`, "Physical footprint"), keeping 60 MB idle and 150 MB at 10k files. Measured that way both pass (30 MB and 43 MB).
- **Linux is not verified.** Work item 4 (Wayland and X11 screenshots) and the Linux column of every number need a Linux machine. The code has no macOS-only API outside `cfg` gates, see "Linux" below.

The 60 fps targets were measured on this M1 Pro on a 60 Hz display, not on the M1 Air floor machine. The frame build times (about 1 ms of the 16.7 ms budget) leave room for a slower machine, but the acceptance criterion asks for the floor machine, so that number is still owed.

## Setup

- Source: branch `task/m02-spike` on `8bd9c05`; the numbers were measured on the working tree that became the spike commit (the code did not change after the measurements, only this report and AGENTS.md).
- Machine: Apple M1 Pro, 32 GB, macOS 27.2.1, two external 2560x1440 displays at 60 Hz. Not the M1 Air 8 GB floor machine.
- Toolchain: Rust 1.100.0. Stack: `gpui-pre =0.3.14`, `gpui-pre-platform =0.3.14` (`font-kit`, `wayland`, `x11`), `gpui-component =0.11.0`. New direct app dependencies: `serde`, `serde_json` (workspace), `raw-window-handle 0.6.2` and, on macOS, `objc2 0.6.5`; both were already in the lock through gpui.
- Release profile from the briefing: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `opt-level = 3`, panic unwind.
- Workload: `namechanger-app --spike --rows N` generates N file names in memory in five shapes (camera files, numbered tracks, dated scans, TV episodes, downloads). The trivial rule prefixes every name with the input text; the prefix is the tinted changed span.
- Driver: a scratch Python script launches the binary with `NAMECHANGER_CONTROL=1 NAMECHANGER_TIMING=1`, talks to the control socket and reads the `timing:` lines the spike prints on stderr.

## Results (macOS)

| Measure | Target | Result | Pass |
| --- | --- | --- | --- |
| App binary, stripped | at most 25 MB | 15.40 MB (15,402,128 bytes) | Yes |
| DMG, UDZO zlib-9, minimal `.app` + Applications link | at most 12 MB | 7.07 MB (7,072,729 bytes) | Yes |
| Idle memory, empty window | at most 60 MB RSS | 88.9 MB RSS, 29.8 MB footprint | RSS no, footprint yes (see verdict) |
| Memory, 10k names loaded | at most 150 MB RSS | 95.8 MB RSS, 43.1 MB footprint | Yes |
| Memory, 100k names loaded | none | 107.7 MB RSS, 55.1 MB footprint; 129.4 MB RSS, 84.6 MB footprint after typing (old and new names held) | |
| Cold start to first frame | at most 300 ms | 188 to 235 ms median, 491 ms for the first launch after the binary was written | Yes, see note |
| Recompute per keystroke, 10k | at most 16 ms | 1.1 ms work, 1.2 ms keystroke to shown (median of 13), max 2.1 ms | Yes |
| Recompute per keystroke, 100k | none | 10.7 ms work and shown (median of 13), max 12.0 ms | |
| Scroll 100k rows, 4 s at 6000 px/s, 3 runs | 60 fps | 719 frames, interval p99 16.75 ms, max 16.76 ms, 0 over 16.7 ms; build p95 1.2 ms, max 2.3 ms | Yes (not floor machine) |
| Drag a rule row, 4 s, 3 runs | 60 fps | 720 frames, 1 interval of 33.2 ms (the first frame of the first run), all others at most 17.2 ms; build max 1.0 ms | Yes (not floor machine) |

Memory is the median of five launches, sampled 3 s after the first frame. Startup is the median of five launches per mode (empty window, spike with 10k, spike with 100k), measured as wall clock from just before `exec` to the end of the first frame's paint; the time from `main` to that paint is 10 ms less. The page cache was warm except for the very first launch, which took 491 ms; there is no way to drop the cache without root, so the true cold start on a freshly booted floor machine is still to be measured.

Comparison: a Swift binary that opens one AppKit window and creates a Metal device has 82.1 MB RSS and 18.4 MB footprint on this machine. gpui and gpui-component add about 7 MB RSS and 11 MB footprint to that floor.

### Startup fix found during the spike

The first build drew its first frame 390 to 450 ms after `main`. A time profile (`xctrace` Time Profiler) put about 130 ms of that in `gpui_component::init`, where the theme resolves `.SystemUIFont` and the default mono family by listing every installed font. `theme::init` now embeds Geist and Geist Mono (as `docs/design.md` asks), installs a theme that names them before `gpui_component::init` runs, so the listing is skipped, and puts the registry's light and dark themes back afterwards. First frame dropped to about 180 ms after `main`, and the per-frame build time while scrolling dropped from 3.2 to 1.1 ms (p50), because text no longer goes through the system font fallback. The three font files add 213 KB to the binary.

### `panic = "abort"`

| Panic strategy | Binary | DMG |
| --- | --- | --- |
| unwind (kept) | 15,402,128 bytes | 7,072,729 bytes |
| abort | 12,657,280 bytes (-2.7 MB, -18 %) | 6,075,956 bytes (-1.0 MB) |

Not kept. Both targets already pass by a wide margin with unwinding, and unwinding keeps a panic in one background task from taking the window down with it. Worth revisiting in milestone 11 if the bundle grows toward the targets; `opt-level = "s"` for cold crates was not tried for the same reason.

### HTTP client

gpui depends unconditionally on `gpui-pre-http-client 0.3.14`, which is an interface crate: `http`, `http-body`, `url`, `serde`, `serde_json`, `futures`, no sockets and no TLS, and it has no feature that removes it (its only feature is `test-support`). gpui installs its own `NullHttpClient`, which fails every request with "No HttpClient available". `cargo tree -p namechanger-app -e normal` lists no `reqwest`, `hyper`, `rustls`, `native-tls`, `openssl`, `ring`, `h2` or `curl`, and the release binary contains no `rustls` or `openssl` strings. The rule "no HTTP client" holds: nothing in the build can open a connection.

## How each part was measured

- **Frame times.** `spike::BenchScroll` and `spike::BenchDrag`, dispatched through the control socket, run a scripted scroll (setting the list's scroll offset every frame) or a scripted drag (driving `RuleRows::drag_to` through the same state machine the mouse uses: down the list and back, nesting during the second second, lifting during the third). Each step runs from `Window::on_next_frame`, which gpui calls at the start of every frame; the interval between two calls is the frame interval. The build time is from the start of the root view's render to the end of the paint of a canvas that paints last, so it covers render, layout, prepaint and paint, but not GPU submission. The window is activated first so gpui does not throttle it. Real trackpad scrolling and mouse drags were not instrumented or tried by hand.
- **Recompute.** One character every 300 ms through the control socket's `type`, so no keystroke goes stale. `work` is the background computation, `shown` is keystroke to the previews being applied on the main thread. A burst of 10 characters in one request applied exactly one result: the nine stale generations stopped early and were dropped.
- **Memory.** `ps -o rss=` and `vmmap --summary` ("Physical footprint").
- **DMG.** A temp dir with `NameChanger.app/Contents/{MacOS/NameChanger,Info.plist}` and an `/Applications` link, `hdiutil create -format UDZO -imagekey zlib-level=9`. No icon, no signature, no licenses file yet.

## Screenshots

In `docs/evidence/m02/` (PNGs are gitignored, regenerate them with the control socket):

- `spike-100k.png`: the spike window with 100k rows before typing.
- `spike-prefix-selection.png`: "Holiday " typed, every new name tinted, the third row selected with the arrow keys.
- `spike-scrolled.png`: after the scroll bench, around row 860.
- `spike-drag-nesting.png`: mid-drag, the "Reformat Date" row dragged right, the dashed ghost showing it lands nested under "Hash".
- `spike-after-drag.png`: after the drop.

## Linux

Not run: this machine has no Linux target, VM or Docker. What the code does for Linux:

- The control socket is a Unix socket and works the same. `screenshot` on X11 reads the window id from the `Xcb` or `Xlib` raw window handle and runs ImageMagick's `import -window`. On Wayland it answers with an error, because Wayland lets no client capture another client's window; evidence there needs the compositor's tool (`grim` with a region, or a portal).
- The only macOS-only code is the `objc2` window lookup in `control.rs`, behind `#[cfg(target_os = "macos")]`, with a `#[cfg(target_os = "linux")]` counterpart. `objc2` is a macOS-only dependency in the app's `Cargo.toml`.
- The startup fix names Geist explicitly, which also avoids gpui-component's Linux path where `.SystemUIFont` maps to a family most desktops lack.

Unverified on Linux: that it builds, every number in the table, Wayland and X11 screenshots, and the 60 fps criterion.

## What milestone 08 can take over

- `file_list.rs`: `FileList` (uniform list, keys up, down, home, end, page up and down, `cmd-up` and `cmd-down`, click to select) and `Preview { name, changed }`.
- `rule_rows.rs`: `RuleRows` with the drag state machine and 120 ms slides (zero under reduce motion), unit-tested for reorder, nest, lift, carrying nested rows and not landing a top-level row inside another row's nested rows.
- `preview.rs`: `Latest` and `Ticket`, the generation-numbered background computation.
- `control.rs`: the control socket.
- `theme.rs`: placeholder dark tokens, the embedded fonts and the startup fix.
- `spike.rs` is the only throwaway part: synthetic names, the prefix rule and the benches.

The brief put the spike under `src/spike/`; the reusable parts live in their own modules instead so milestone 08 can keep them, and only `src/spike.rs` is meant to go.

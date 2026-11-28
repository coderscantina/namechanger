# Milestone 12 evidence: release gate

## Verdict

**Not releasable from this machine alone.** Everything that can run on one Mac without the org secrets passes: every briefing target measured on macOS passes except idle memory read as RSS, the end-to-end run on a fresh demo copy passes with identical tree checksums after the app's undo and after the CLI's undo, `release.sh --dry-run` works, and the release workflow passes `actionlint`. What is left needs hardware, secrets or a remote: the M1 Air floor machine, every Linux number and the Linux end-to-end run, Developer ID signing, notarization, a tagged pre-release and a cask install.

Needs Mike:

- **Restate the memory targets as physical footprint.** The briefing says "at most 60 MB RSS" idle and "at most 150 MB RSS" with 10k files. The shipped app idles at 94.5 MiB RSS but 36.0 MiB footprint; with 10k files it is 115.1 MiB RSS and 58.2 MiB footprint. Milestone 02 showed a bare Swift AppKit window with a Metal device already has 82 MB RSS, because RSS counts the shared framework pages every Cocoa process maps, so 60 MB RSS is out of reach for any macOS GUI app. Recommendation: restate both as physical footprint (`vmmap --summary`, what Activity Monitor shows), keep 60 MB and 150 MB. Measured that way both pass with room. The bench records both, so nothing has to change in the tooling. On Linux the bench reads RSS from `/proc/<pid>/status` and uses the private pages from `smaps_rollup` as the footprint.
- **The DMG is at 11.93 MB of 12 MB** (11,932,000 bytes; `du -h` rounds it to 12M). It passes, but with 0.6 % margin. Milestone 02's spike DMG was 7.1 MB; the real app adds metadata, the CLI, the icon and the 9.6k-line license file. Next steps if it grows: `panic = "abort"` (milestone 02 measured -1.0 MB on the DMG), ULFO or LZFSE instead of UDZO (macOS 10.11+ reads both), or `opt-level = "s"` for cold crates. My pick would be LZFSE (`-format ULFO`), since it keeps unwinding and costs no code.
- **The prerequisites in the milestone index are still open**: the signing secrets on `coderscantina/namechanger` and a Linux x64 reference machine. The repo has no remote yet.

## Setup

- Source: branch `task/m12-release` on top of `3bd340b`. The app and CLI binaries were built by `scripts/bundle.sh` from `3bd340b` (this milestone changes no app, CLI or library code); the bench binary from `a45a712`, whose JSON says `465883b-dirty` because it ran before the last commit, which only shortens the app path in a note.
- Machine: Apple M1 Pro (MacBookPro18,1), 32 GB, macOS 27.2.1, internal SSD, APFS. **Not the M1 Air 8 GB floor machine**, and not idle: load average 4 to 6 from other processes during the runs.
- Toolchain: Rust 1.100.0, cargo-about 0.9.3, shellcheck, actionlint. `gpui-pre =0.3.14`, `gpui-component =0.11.0`.
- Fixtures: demo set (`cargo xtask fixtures demo --out <scratch>`, digest `ff37837a…592678a`, 75 entries) copied to a fresh scratch folder; capacity set (digest `50e3f774…c45352`, 100,000 files) at `~/.cache/namechanger-fixtures/capacity`.

## What was built

- `cargo xtask bench` (`crates/xtask/src/targets.rs`, `app_probe.rs`): one row per briefing target plus the engine rows, printed as a table, `--out <file>` writes JSON lines (`measure`, `value`, `unit`, `target`, `pass`, `note`, `rev`, `os`, `machine`, `date`), `--compare <file>` prints the change against an earlier run, `--fail-over <percent>` makes the run exit 1 when a measure got that much worse, `--app <binary>` picks the app (default: the release `namechanger-app` next to xtask).
  - Sizes: the newest `dist/NameChanger-*.dmg` and `dist/NameChanger.app/Contents/MacOS/namechanger-app`, decimal MB.
  - App: launches the binary with `NAMECHANGER_CONTROL=1`, `NAMECHANGER_TIMING=1` and a fresh `NAMECHANGER_DATA_DIR`. Cold start is the wall clock from just before spawn to the `unix_ms` of the `timing: first-frame` line (five launches, median). Memory is `vmmap --summary` "Physical footprint" and `ps -o rss=` 3 s after the first frame, idle (five launches) and with 10,000 files imported from a folder passed on the command line, polled through `state` until all rows show (three launches). The app quits through `app::Quit` on the socket.
  - Engine: `crate::bench` as before; 10k previews are marked against the 16 ms keystroke target, 10k compose of the original and typical lists against milestone 03's 8 ms budget.
  - Import: `namechanger_fs::import` of the capacity set, recursive, five runs (writes the set first when it is missing).
  - Apply: 10,000 files in a temp dir, imported, composed (`-done` suffix), planned with `build_plan` and applied with `Journal::apply` into a temp data dir; only the apply is timed, three runs.
- `release.sh`: Shot Studio's flow. Main only, clean tree, cargo, perl, jq and cargo-about present, CalVer `YY.M.D` (same day `.N`, crate version `YY.M.D-N`), `cargo update --workspace`, `scripts/licenses.sh`, CHANGELOG section from the `## Unreleased` notes, an optional highlights file and the gitmoji commit subjects since the last tag (Features, Fixes, Performance, Security, Interface, Other), `🔖 release X` commit, annotated tag `vX-<short sha>`, never pushes and prints `git push --atomic origin HEAD:main refs/tags/<tag>`. With a remote it fetches, refuses a main that is behind or diverged, and checks CI on HEAD through `gh`. `--dry-run` runs the read-only checks, lists what would stop the release and prints the version and section; `--yes` skips the prompt.
- `.github/workflows/release.yml`: on `v*` tags. `check` validates the tag against the crate version and the short sha, extracts the notes from CHANGELOG.md and waits for CI on the release commit. `macos` imports the `.p12` into a temp keychain (`MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD`, `MACOS_SIGN_IDENTITY` or the identity found by `APPLE_TEAM_ID`), enables `NOTARIZE=1` when `APPLE_ID` and `APPLE_APP_PASSWORD` are set, runs `scripts/bundle.sh`, deletes the keychain, writes the cask `version` and `sha256` to the run summary. `linux` runs on `ubuntu-latest` (x64) and `ubuntu-24.04-arm` (arm64), installs the gpui libraries and appimagetool 1.9.1 (checksum-pinned, extract-and-run since runners lack FUSE), runs `scripts/package-linux.sh`. `publish` makes one GitHub release with the DMG, both tarballs and both AppImages, a draft when the macOS job did not notarize. Actions are pinned by SHA as in `ci.yml`; `actionlint` passes.
- README: the public page, leading with "the list reads like the name", three dark screenshots from the bundled app on demo data in `docs/assets/` (music rules with the tinted new names, the Number editor on photos, History after a rename; 1280x800, 107 to 194 KB each, no row selected so no local path shows), install via the Homebrew cask and the DMG with the CLI link, the AppImage and tarball, CLI usage, build from source, the MRR Software independence note, license, the existing centered header and badmike footer.
- CHANGELOG: an `## Unreleased` section summarizing 1.0 with gitmoji bullets, which `release.sh` turns into the dated section.

## Bench (macOS)

`scripts/bundle.sh` (ad hoc signed), then `cargo run --release -p xtask -- bench --app "$PWD/dist/NameChanger.app/Contents/MacOS/namechanger-app" --out bench.jsonl`. The app is the hardened-runtime binary from the bundle; `vmmap` reads it fine.

| Target | Briefing | Measured | Result |
| --- | --- | --- | --- |
| DMG size | at most 12 MB | 11.93 MB | Pass, 0.6 % margin |
| App binary, stripped | at most 25 MB | 18.77 MB | Pass |
| Idle memory, empty window | at most 60 MB RSS | 94.5 MiB RSS, 36.0 MiB footprint | RSS miss, footprint pass (decision above) |
| Memory with 10k files | at most 150 MB RSS | 115.1 MiB RSS, 58.2 MiB footprint | Pass both |
| Cold start to first frame | at most 300 ms | 211 ms (203 ms from `main`) | Pass, warm page cache |
| Preview recompute, 10k, name-only | at most 16 ms | 2.4 / 5.5 / 12.2 ms (original / typical / heavy list, with the conflict check) | Pass |
| Import 100k files | at most 1.5 s | 0.15 s, first batch 7.6 ms | Pass, warm page cache |
| Apply 10k renames, local APFS | at most 2 s | 0.88 s | Pass |

An earlier run with the release binary from the target dir (not the bundle) gave the same picture: 189 ms cold start, 35.7 / 93.7 MiB idle, 58.4 / 114.6 MiB with 10k files, import 0.10 s, apply 0.87 s. A third run with `--compare` against it and `--fail-over 25` exited 1 and named two 100k engine rows that were 26 to 28 % slower under load, which shows the gate works and how noisy this machine was.

The keystroke target in the app itself (compose plus the frame, not the engine alone) was measured in milestones 08 and 10: compose 5 to 8 ms median and frame 3 to 4 ms median on 10k files, under the same kind of load.

JSON lines:

```json
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"dmg_size","note":"NameChanger-0.0.0.dmg","os":"macos","pass":true,"rev":"465883b-dirty","target":12.0,"unit":"MB","value":11.932}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"binary_size","note":"namechanger-app in the bundle, stripped","os":"macos","pass":true,"rev":"465883b-dirty","target":25.0,"unit":"MB","value":18.77}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"cold_start","note":"spawn to first frame painted, median of 5, main to frame 203 ms, warm page cache","os":"macos","pass":true,"rev":"465883b-dirty","target":300.0,"unit":"ms","value":210.613}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"idle_footprint","note":"empty window, physical footprint; the target was written as RSS","os":"macos","pass":true,"rev":"465883b-dirty","target":60.0,"unit":"MiB","value":36.0}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"idle_rss","note":"empty window, RSS","os":"macos","pass":false,"rev":"465883b-dirty","target":60.0,"unit":"MiB","value":94.484}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"files_10k_footprint","note":"10k files imported, physical footprint; the target was written as RSS","os":"macos","pass":true,"rev":"465883b-dirty","target":150.0,"unit":"MiB","value":58.2}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"files_10k_rss","note":"10k files imported, RSS, app dist/NameChanger.app/Contents/MacOS/namechanger-app","os":"macos","pass":true,"rev":"465883b-dirty","target":150.0,"unit":"MiB","value":115.047}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_original_10k_compose","note":"median of 51, fastest 0.64 ms","os":"macos","pass":true,"rev":"465883b-dirty","target":8.0,"unit":"ms","value":0.65}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_original_10k_preview","note":"median of 51, fastest 2.39 ms","os":"macos","pass":true,"rev":"465883b-dirty","target":16.0,"unit":"ms","value":2.44}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_typical_10k_compose","note":"median of 51, fastest 2.28 ms","os":"macos","pass":true,"rev":"465883b-dirty","target":8.0,"unit":"ms","value":2.372}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_typical_10k_preview","note":"median of 51, fastest 5.23 ms","os":"macos","pass":true,"rev":"465883b-dirty","target":16.0,"unit":"ms","value":5.445}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_heavy_10k_compose","note":"median of 51, fastest 8.86 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":9.058}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_heavy_10k_preview","note":"median of 51, fastest 11.66 ms","os":"macos","pass":true,"rev":"465883b-dirty","target":16.0,"unit":"ms","value":12.191}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_original_100k_compose","note":"median of 11, fastest 6.48 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":6.711}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_original_100k_preview","note":"median of 11, fastest 24.88 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":25.1}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_typical_100k_compose","note":"median of 11, fastest 23.10 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":23.491}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_typical_100k_preview","note":"median of 11, fastest 54.08 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":55.244}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_heavy_100k_compose","note":"median of 11, fastest 92.47 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":93.696}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"engine_heavy_100k_preview","note":"median of 11, fastest 122.09 ms","os":"macos","pass":null,"rev":"465883b-dirty","target":null,"unit":"ms","value":124.998}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"import_100k","note":"100000 files, median of 5, first batch 7.6 ms, warm page cache","os":"macos","pass":true,"rev":"465883b-dirty","target":1.5,"unit":"s","value":0.146}
{"date":"2026-11-28T18:46:20.897612Z","machine":"Apple M1 Pro MacBookPro18,1 32 GB, macOS 27.2.1","measure":"apply_10k","note":"plain renames with the journal, temp dir on the local volume, median of 3","os":"macos","pass":true,"rev":"465883b-dirty","target":2.0,"unit":"s","value":0.877}
```

## End-to-end run (macOS)

Driver: a scratch Python script on the control socket of `dist/NameChanger.app/Contents/MacOS/namechanger-app` and the bundled `namechanger` CLI, with the data dir in the scratch folder next to the tree. The tree checksum is SHA-256 over every entry's relative path and the SHA-256 of its contents (`dir` for folders, the target for links), truncated to 16 hex digits; "same contents" compares the sorted content digests, so a file lost or duplicated by a rename would show.

Steps: launch with the tree (imports it with every subfolder, as a drop does), save the default list as "Plain", then for each preset: a kind filter chip, the composition example built with `⌘K`, typing, Tab, the Count menu and Space on rows, saved in the presets popover, Rename with `⌘↩`, back to "Plain" from the popover and Clear all filters. Then quit, relaunch, `⌘Y`, Undo on each History entry newest first (clicked at their positions), quit. Then the CLI applies the saved Music preset and undoes it.

- Photos: the first composition example (Date taken `YYYY-MM-DD`, `" "`, Number 3 digits per folder, Original off, lowercase under Extension) on Kind Images.
- Music: the fourth example (Artist, `" - "`, Track 2 digits, `" "`, Title, Original off, Remove accents in Whole name) on Kind Audio.
- Documents: the second example (Reformat date under Original, `DD.MM.YYYY` picked from the scan, to `YYYY-MM-DD`) on Kind Documents.

Result: **pass**. The tree after both undos has the checksum it had before (`624015333e669aad`), and after the three applies and the CLI apply the content digests were unchanged, so no file was lost or doubled. The CLI's Music rename gave exactly the paths the app's did. Two things to know when reading the log: the photo example gives `" 001.jpg"` (leading space, with a "Date taken missing" warning) for `IMG-20240901-WA0003.jpg` and the screenshot, which have no EXIF date; that is the contract's empty fallback, and the CLI shows the same warning. Undoing the oldest apply from History restores its rules (the photo list), as milestone 10 specified.

```text
fresh copy <demo>: 75 entries, tree 624015333e669aad
app dist/NameChanger.app/Contents/MacOS/namechanger-app
session 1: imported 65 files recursively (launched with the folder, as a drop)
saved preset 'Plain': ['plain.toml']
photo rules: [' Original name (off)', ' Date taken, YYYY-MM-DD', ' “ ”', ' Number from 1, 3 digits, per folder', ' Whole name', ' Extension', '*  lowercase']
saved preset 'Photos': ['photos.toml', 'plain.toml']
photos: 34 rows shown, filters ['kind [Image]'], errors []
  Downloads/IMG-20240901-WA0003.jpg ->  001.jpg
  Photos/Christmas/IMG_5310.JPG -> 2024-12-24 001.jpg
  Photos/Christmas/IMG_5311.JPG -> 2024-12-24 002.jpg
  Photos/Christmas/IMG_5312.JPG -> 2024-12-24 003.jpg
  applied: Applied(34)
music rules: [' Original name (off)', ' Artist', ' “ - ”', ' Track, 2 digits', ' “ ”', ' Title', ' Whole name', '*  Remove accents', ' Extension']
saved preset 'Music': ['music.toml', 'photos.toml', 'plain.toml']
music: 11 rows shown, filters ['kind [Audio]'], errors []
  Music/Mixed/01 - intro.mp3 -> The Openers - 01 Intro.mp3
  Music/Mixed/Artist_-_Song_(Official Video).mp3 -> Artist - 02 Song.mp3
  Music/Mixed/bonus track (live).mp3 -> Live Band - 03 Bonus Track.mp3
  Music/Mixed/Sigur Rós - Hoppípolla.mp3 -> Sigur Ros - 04 Hoppipolla.mp3
  applied: Applied(11)
document rules: [' Original name', '*  Dates DD.MM.YYYY to YYYY-MM-DD', ' Whole name', ' Extension']
saved preset 'Documents': ['documents.toml', 'music.toml', 'photos.toml', 'plain.toml']
documents: 13 rows shown, filters ['kind [Document]'], errors []
  Downloads/Final_FINAL_v3 (copy).docx -> Final_FINAL_v3 (copy).docx
  Downloads/invoice (1).pdf -> invoice (1).pdf
  Downloads/invoice (2).pdf -> invoice (2).pdf
  Downloads/Report%20Q3%202024.pdf -> Report%20Q3%202024.pdf
  applied: Applied(3)
quit: exit 0
after three applies: 75 entries, 48 new paths, tree 9fbbe176b7b4d8ef, same contents: True
session 2: relaunched, 65 files, can_undo None
undo 1 from History: activity Reversed { done: "Put back 3 old names", skipped: [] }, sheet history, tree 6abe2e02b97c753d
undo 2 from History: activity Reversed { done: "Put back 11 old names", skipped: [] }, sheet history, tree 15168703a3de8061
undo 3 from History: activity Reversed { done: "Put back 34 old names", skipped: [] }, sheet history, tree 624015333e669aad
rules after the undos: ['*Original name (off)', ' Date taken, YYYY-MM-DD', ' “ ”', ' Number from 1, 3 digits, per folder', ' Whole name', ' Extension', '   lowercase']
quit: exit 0
after undo from History: tree 624015333e669aad, equal to before: True
$ namechanger presets list
Documents  (documents.toml)
Music  (music.toml)
Photos  (photos.toml)
Plain  (plain.toml)
$ namechanger rename --preset Music --recursive --kind audio --apply <demo>  (exit 0)
renamed   runs/e2e/demo/Music/Mixed/01 - intro.mp3 -> The Openers - 01 Intro.mp3
renamed   runs/e2e/demo/Music/Mixed/Artist_-_Song_(Official Video).mp3 -> Artist - 02 Song.mp3
renamed   runs/e2e/demo/Music/Mixed/bonus track (live).mp3 -> Live Band - 03 Bonus Track.mp3
renamed   runs/e2e/demo/Music/Mixed/Sigur Rós - Hoppípolla.mp3 -> Sigur Ros - 04 Hoppipolla.mp3
renamed   runs/e2e/demo/Music/Re/track01 Ingrid.flac -> Cafe Tacvba - 01 Ingrid.flac
renamed   runs/e2e/demo/Music/Re/track02 Las Flores.flac -> Cafe Tacvba - 02 Las Flores.flac
renamed   runs/e2e/demo/Music/Re/track03 Esa Noche.flac -> Cafe Tacvba - 03 Esa Noche.flac
renamed   runs/e2e/demo/Music/Re/track04 Pinche Juan.flac -> Cafe Tacvba - 04 Pinche Juan.flac
renamed   runs/e2e/demo/Music/Re/track05 Chilanga Banda.flac -> Cafe Tacvba - 05 Chilanga Banda.flac
renamed   runs/e2e/demo/Music/Re/track06 El Aparato.flac -> Cafe Tacvba - 06 El Aparato.flac
renamed   runs/e2e/demo/Music/Re/track07 Las Batallas.flac -> Cafe Tacvba - 07 Las Batallas.flac
11 files: 11 to rename, 0 unchanged, 0 with warnings, 0 in conflict
Renamed 11 items. Undo with `namechanger undo`.
after CLI apply: tree ee4deec619ac2567, equal to the app's music rename: True, same contents: True
$ namechanger history
20261128-183932-288189  2026-11-28 19:39:32  apply                      11 items  complete  can undo
20261128-183929-091993  2026-11-28 19:39:29  undo of 20261128-183843-228529     34 items  complete
20261128-183926-647485  2026-11-28 19:39:26  undo of 20261128-183905-997453     11 items  complete
20261128-183924-221024  2026-11-28 19:39:24  undo of 20261128-183918-240730      3 items  complete
20261128-183918-240730  2026-11-28 19:39:18  apply                       3 items  complete
20261128-183905-997453  2026-11-28 19:39:05  apply                      11 items  complete
20261128-183843-228529  2026-11-28 19:38:43  apply                      34 items  complete
$ namechanger undo  (exit 0)
Undone: 11 renames, entry 20261128-183932-320234.
after CLI undo: tree 624015333e669aad, equal to before: True
PASS
```

Screenshots in `docs/evidence/m12/` (PNGs are gitignored): `e2e-photos`, `e2e-music`, `e2e-documents` (each rule list before its Rename), `e2e-history` and `e2e-history-1` to `-3` (History before and after each undo). The README screenshots come from the same app and driver.

Linux: **not run.** This machine has no Linux target, VM or container.

## `release.sh --dry-run`

On `task/m12-release` at `465883b`, no remote. `shellcheck release.sh scripts/*.sh` is clean. The CHANGELOG rewrite (replace `## Unreleased`, or insert above the newest section, or append to a file without sections) was checked by running the script's awk program on scratch copies; a real run was not made, since it commits and tags.

```text
release would stop: releases are cut from main, this is task/m12-release
No origin remote yet. Add it before pushing: git remote add origin https://github.com/coderscantina/namechanger

Would release 26.11.28 (crate version 26.11.28) with 44 commits since the first commit.
The tag would be v26.11.28-<short sha of the release commit>, the release commit's parent is 465883b.
1 check(s) above would stop the release.

## 26.11.28

The first release. NameChanger builds each new name from a rule list that reads like the name, shows every new name before anything moves, and can undo any rename, even after a crash.

- ✨ Build names from parts: text, the original name, dates, numbers, EXIF, audio tags, PDF info, file fields, hashes, Smart Extract and folder names
- ✨ Change any part on its own or the whole name: find and replace, regular expressions, insert, move, change case, truncate, remove characters, reformat dates and make unique
- ✨ See every new name live as you type, with the changed span tinted and conflicts named before you press Rename
- ✨ Rename safely: exclusive renames, swaps and cycles through temp names, a journal that survives a crash, and undo and redo from History, also after a restart
- ✨ Save rules as presets and share them as versioned TOML files with the CLI
- ✨ Import folders with every subfolder, filter by kind, name, size, pattern and date taken, and sort naturally or by hand
- ✨ Use the `namechanger` command for the same presets from a terminal: dry run by default, `--apply`, `--json`, history, undo and redo
- ✨ Open files and folders from Finder's "Open with", the Dock and the "Rename with NameChanger" service
- 🌐 English and German
- 💄 Dark and light themes with six accents, keyboard control throughout and reduce motion honored
- 📦 A signed and notarized DMG and a Homebrew cask for macOS 26 on Apple Silicon, a tarball and an AppImage for Linux x64 and arm64

### Features

- ✨ generate deterministic fixture trees with real metadata
- ✨ read exif, audio, pdf and file metadata and hash files with a shared cache
- ✨ add the gpui spike: virtual file list, draggable rule rows and a control socket
- ✨ compose names, scan dates and plan renames in core
- ✨ import folders in parallel batches, filter and sort the list
- ✨ apply plans with exclusive renames, a journal, undo, redo and crash recovery
- ✨ add the namechanger command: rename, presets, history, undo, redo and scan-dates
- ✨ open the real window with import, live preview, inspector and apply
- ✨ give file kinds a readable, localized name
- ✨ edit every part and change in the rule list
- ✨ output the readable kind name and keep the identifier as its own field
- ✨ add presets, rename undo and history, recovery, filters and import options to the app
- ✨ say how far an interrupted rename got and redo a given undo
- ✨ read the apple creation date of movies before the mvhd time

### Fixes

- 🐛 replace cached metadata of a changed file and clear it on re-import
- 🐛 keep dates out of the smart extract version pattern
- 🐛 fall back to /tmp when the control socket path is too long

### Performance

- ⚡️ benchmark 10k and 100k name-only compositions
- ⚡ free old previews off the main thread and time the compose per keystroke
- ⚡ measure every briefing target in cargo xtask bench

### Interface

- 💄 show the chosen settings as the strongest ink, the others muted
- 💄 polish the app for 1.0: popover highlights, token reference, focus and result line

### Other changes

- 📝 add kickoff doc set for the namechanger rewrite
- 🏗️ scaffold the workspace and the core contract types
- 📌 record the gpui revision and every crate pin in the manifest
- 👷 run checks on macos and linux and add the community files
- 📝 fill in checks, demo and gotchas, add the milestone 01 evidence
- 📝 add the milestone 04 evidence and the metadata checks and gotchas
- 📝 record the milestone 02 spike numbers and the go verdict
- 📝 add the milestone 03 evidence with benchmark numbers
- 📝 add the milestone 06 evidence with import timings
- 📝 add the milestone 05 evidence with crash log and apply timings
- 🔧 check the app's locale catalogs with cargo xtask locales
- 📝 record the milestone 08 design pick, evidence and app demo
- 📦 package the app for macOS and Linux and open paths from the system
- 📝 record the rule editor evidence, design rules and demo lines
- 📝 fix the reformat date example in the rule editor brief
- 📝 record the presets, history and recovery evidence, design rules and demo lines
- ♻️ share one preset store and the naming settings between app and cli
- 📝 record the library polish evidence
- 📝 correct the library polish evidence
- 📝 record the polish pass, its design rules and the timing gotchas
- 👷 cut releases with release.sh and build them in the release workflow
- 📝 write the public readme with dark screenshots and the 1.0 changelog notes
```

## Release workflow

`actionlint .github/workflows/release.yml`: clean. Not run: the repo has no remote, so no tag was pushed and no workflow ran. The jobs call the scripts milestone 11 checked locally (`scripts/bundle.sh` here, ad hoc; `scripts/package-linux.sh` only through shellcheck).

## Acceptance criteria of milestone 12

| Criterion | Result |
| --- | --- |
| Every target met on the M1 Air and the Linux x64 machine, or the miss reported to Mike | Partly. Every target measured on an M1 Pro with macOS 27.2.1; all pass except idle RSS, reported above with the evidence and the recommendation. Neither the M1 Air nor a Linux machine was available |
| The end-to-end run passes on both platforms with no file lost, checked by tree checksums before and after undo | macOS: met (log above). Linux: not run |
| A dry run of `release.sh` and a tagged pre-release produce signed, notarized artifacts and a working cask install | Dry run: met. Tagged pre-release, signing, notarization and cask install: not done (no remote, no secrets, and pushing or tagging is outside this task) |
| Every milestone in the index is complete with its evidence linked | Not met: the index still says Planned for every milestone; the list below is for the integration owner |

## Acceptance criteria still not met, all milestones

For the integration owner updating the index. "Floor machine" means the M1 Air 8 GB with macOS 26; every timing so far is from an M1 Pro 32 GB with macOS 27.2.1 and a warm page cache.

| Milestone | Criterion | What is missing |
| --- | --- | --- |
| 01 | The checks pass on both CI runners | No remote, so CI never ran; Linux never built |
| 02 | Scrolling 100k rows and dragging hold 60 fps on the floor machine | Measured on the M1 Pro only (0 frames over 16.7 ms) |
| 02 | The window works on Wayland and X11, with screenshots | Linux not run |
| 03 | 10k name-only compositions at most 8 ms on the floor machine | M1 Pro: 0.65 and 2.37 ms (original, typical); floor machine not measured |
| 04 | 10k EXIF dates cold at most 1.5 s on the floor machine | M1 Pro, warm page cache: 121 ms; floor machine and a cold cache not measured |
| 05 | Renames on a case-sensitive volume: ext4 on Linux | Only the APFS image ran; Linux not run |
| 05 | 10k renames at most 2 s on the floor machine | M1 Pro: 0.88 s; floor machine not measured. A case-only batch (two steps per file) took 1.6 s on the M1 Pro and may pass 2 s there |
| 06 | 100k import at most 1.5 s, first rows within 100 ms, on the floor machine | M1 Pro, warm cache: 0.15 s and 7.6 ms; floor machine and cold cache not measured |
| 08 | Typing on 10k files updates every row within one frame | Met for the work (compose plus frame about 8 to 13 ms median in milestone 10); keystroke to painted frame was 19 to 24 ms on a loaded machine, which includes the wait for the next display refresh. An idle floor-machine run is owed |
| 11 | The signed DMG opens on a clean macOS 26 account without a Gatekeeper warning, accepts a Services request and a Dock drop | Needs the signing secrets and notarization; only ad hoc signing ran. Services was triggered through `NSPerformService` and opens through `open -a`, not by hand from Finder and the Dock |
| 11 | The AppImage runs on clean Linux x64 and arm64 under Wayland and X11 and accepts "Open with" | Linux not run |
| 12 | Every target on the M1 Air and the Linux x64 machine | See above |
| 12 | End-to-end run on Linux | Not run |
| 12 | A tagged pre-release with signed, notarized artifacts and a working cask install | Not done |
| 12 | Every milestone complete in the index | Waits on the rows above |

Open questions for Mike from earlier evidence, still unanswered: the design picks of milestones 08, 09 and 10 are marked Proposed in `docs/design.md`; a preset click applies it (milestone 10). New here: the memory targets as footprint and the DMG margin.

## Checks

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`: pass. New tests: `targets::tests` (compare fails only past the limit, JSON lines read back as a baseline) and `app_probe::tests` (timing fields, vmmap sizes).
- `shellcheck release.sh scripts/*.sh`: clean. `actionlint`: clean.
- `./release.sh --dry-run`: output above, nothing changed (`git status` clean afterwards).

## Not verified

- Linux: the bench's Linux branches (`/proc` memory, AppImage size, CPU name) compile only behind `cfg` and never ran; the Linux jobs of the release workflow; the Linux end-to-end run.
- The floor machine, an idle machine and a cold page cache for every timing.
- A real `release.sh` run (commit, tag), the release workflow, Developer ID signing, notarization, stapling, Gatekeeper on a clean account, `brew install --cask` from the tap and `brew audit` of the cask.
- appimagetool 1.9.1 on the runners: the checksums were taken from the release assets, the tool itself was not run here.

## Follow-ups

- `namechanger-fs` and `namechanger-meta` both have an example named `bench`, so `cargo test --workspace` warns about an output filename collision (cargo issue 6313, may become an error). Renaming one, for example `namechanger-meta`'s to `meta-bench`, fixes it.
- The photo example leaves a leading space when a file has no EXIF date (`" 001.jpg"`). It follows the contract and warns, but a preset author easily misses it; a default fallback such as the modified date, or trimming whitespace from the composed name, would be friendlier. That is a contract change for Mike.
- After milestone 12 closes, the 1.1 milestones for Object Recognition and Location can be planned.

## First release, 2026-11-28

- Repo `coderscantina/namechanger` created public. The six signing secrets are repo secrets (the org had none this repo could see): the Developer ID identity exported from Mike's login keychain with its G2 intermediate, plus his Apple ID and an app-specific password.
- CI went green on macOS and Ubuntu after three Linux-only fixes: two redundant casts clippy flags on Linux, and an undo test that recreated a file in a way ext4 can give the old inode back.
- Release tags are plain `vYY.M.D` from this release on, as Mike asked for `v26.11.28` (decision 0007 updated).
- `release.sh --yes` cut `🔖 release 26.11.28` and tag `v26.11.28`. The release workflow passed every job and published https://github.com/coderscantina/namechanger/releases/tag/v26.11.28 with the DMG, two tarballs and two AppImages.
- The downloaded DMG and the app in it pass `spctl` as "Notarized Developer ID" and `stapler validate`. DMG sha256 `57dfd200518fd3faa57e9bb6240419e6c72ee110177b2497cb1312ecc641ddd6`, 11,967,616 bytes.
- Cask `Casks/namechanger.rb` is in `coderscantina/homebrew-tap` and passes `brew style`. `brew audit` and `brew install` were not run: this machine doesn't trust the tap, and trusting it is Mike's call.
- A local bundle was also built, Developer ID signed, notarized and stapled in `dist/` (not in git).

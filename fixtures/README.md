# Fixtures

Test and demo data is generated, never copied from personal folders ([0009](../docs/decisions/0009-generated-fixtures-only.md)). Only small fixtures live in Git: one preset per schema version under `presets/`.

## Generate

```sh
cargo xtask fixtures [correctness|demo|capacity|all] [--out <dir>]
```

`all` is the default. Each set is written to `<dir>/<set>/` with its manifest at `<dir>/<set>.manifest`. Without `--out`:

| Set | Tree | Use |
| --- | --- | --- |
| `correctness` | `~/.cache/namechanger-fixtures/correctness/` | Edge cases for core, meta and fs tests |
| `demo` | `.demo/demo/` in the workspace | The app demo and screenshots |
| `capacity` | `~/.cache/namechanger-fixtures/capacity/` | The 100k import, preview and apply targets |

The generator prints one line per set: name, manifest digest, entry count, runtime and path. Running it again over an earlier tree rewrites it in place and removes whatever a rename or a test left behind, so renaming inside a generated tree is safe. A folder at the target path without a manifest next to it is refused, so `--out` never deletes anything the generator did not write.

Tests can write a set into a temp dir with `xtask::fixtures::generate(Set::Correctness, dir)`.

## Determinism

The same commit gives the same manifest digest on every run and machine. Contents are fixed bytes, every file and folder gets a fixed mtime, and the manifest is read back from disk in byte order of the path:

```text
f <sha256 of contents> <mtime> <path>
d - <mtime> <path>/
l <sha256 of link target> - <path>
```

Symlink mtimes are not set or recorded. Compare two runs with `cmp a/correctness.manifest b/correctness.manifest`.

## Sets

### correctness

| Folder | What it covers |
| --- | --- |
| `unicode/` | `Café.txt` in NFC (`nfc/`) and NFD (`nfd/`), kept in separate folders because APFS treats them as one name; German `ß`, emoji, CJK, ligatures `Æ` and `Œ` |
| `case/` | Case-only targets: `Photo.JPG`, `readme.TXT`, `MIXED case.md` |
| `swap/` | `a.txt` and `b.txt`, contents `a` and `b`, for a swap |
| `cycle/` | `1.txt`, `2.txt`, `3.txt`, contents `1` to `3`, for the cycle 1 to 2 to 3 to 1 |
| `collision/` | `report 1.txt`, `report_1.txt`, `report-1.txt`: replacing `_` and `-` by a space makes all three collide |
| `packages/` | `Example.app/Contents/...` and `Holiday.photoslibrary/...` (packages), `plain folder.app.backup/` (not a package) |
| `hidden/` | `.hidden.txt`, `.zshrc`, `.config/settings.toml` and `visible.txt` |
| `extensions/` | `.tar.gz`, `.tar.bz2`, `.tar.xz`, `.tar.zst`, `report.final.txt`, `no_extension`, `trailing dot.`, `UPPER.TXT`, ` leading space.txt` |
| `nested/` | Three levels deep, a folder with spaces and an empty folder |
| `dates/dmy/` | `DD.MM.YYYY` names where `13.01.2024` proves day first |
| `dates/mdy/` | `MM-DD-YYYY` names where `09-13-2024` proves month first |
| `dates/ambiguous/` | `03.04.2024` and `05.06.2024`: nothing above 12, the scan has to ask |
| `dates/formats/` | `YYYY-MM-DD`, `YYYY_MM_DD`, `YYYYMMDD`, `DD.MM.YY`, `YYYY-MM`, `1 Sep 2024`, `Sep 1, 2024`, German `3 Okt 2024` and `24 Dezember 2024`, the invalid `31.02.2024` and `2024-13-01`, and the non-date `1.2.3` |
| `media/` | Files with the metadata below, a JPEG without EXIF, `Show.Name.S01E02.1080p.mkv` and `[Draft] Notes (v2).txt` from the composition examples |
| `links/` | Symlinks to a file, to a folder and a dangling one |

Known metadata in `media/`:

| File | Values |
| --- | --- |
| `IMG_4821.JPG` | 64 x 48. EXIF taken `2024:09:01 14:03:00`, offset `+02:00`, make `Canon`, model `Canon EOS R6`, lens `RF24-105mm F4 L IS USM`, ISO 400, f-number 28/10, exposure 1/250 s, focal length 35/1 mm. mtime 2024-09-01 12:03:00 UTC |
| `no exif.jpg` | 16 x 16, no APP1 segment |
| `track07 Song Name.flac` | Vorbis comments: title `Song Name`, artist and album artist `Café Tacvba`, album `Re`, track 7 of 12, disc 1 of 1, date `1994`, genre `Rock`. 16-bit mono 44.1 kHz, 16384 samples of silence |
| `01 Intro.mp3` | ID3v2.4, UTF-8: the same tags with title `Intro`, track `1/12`, disc `1/1`. Eight silent MPEG-1 Layer III frames |
| `Holiday Report 09.01.2024.pdf` | Info: title `Holiday Report`, author `Alex Example`, subject `Trip to Italy`, created `D:20240109093000+01'00'`, 3 pages |

### demo

- `Photos/Italy 2024/`: 26 JPEGs from a Canon EOS R6 (`IMG_####.JPG`), a Sony ILCE-7M4 (`DSC0####.JPG`) and a Pixel 8 (`PXL_...jpg`) over four days, with varied ISO, aperture, shutter and focal length. mtime equals the time taken.
- `Photos/Christmas/`: six more Canon shots and a screenshot without EXIF.
- `Music/Re/`: seven FLAC tracks named `trackNN Title.flac` with full tags. `Music/Mixed/`: four MP3s with messy names.
- `Scans/`: six PDFs with info dictionaries, dates in names in several formats.
- `Downloads/`: messy download names (`invoice (1).pdf`, `Final_FINAL_v3 (copy).docx`, `Report%20Q3%202024.pdf`, double spaces).
- `TV/Show Name/`: episodes as `Show.Name.S01E02.1080p.mkv`, `s01e03`, `1x04` and `2160p`.

### capacity

100 folders `dNN/` of 10 folders `sN/` of 100 files, 100,000 files in all. Every tenth file is `IMG_NNNNN.JPG` with EXIF from one of three cameras (10,000 JPEGs), the rest are `file NNNNN draft.txt`. About 400 MB on APFS because of 4 KiB blocks. Generating takes about 7 s on an M1 Pro.

## File formats

The writers in `crates/xtask/src/fixtures/` produce the smallest valid files the metadata readers accept, checked with `sips`, `ffprobe`, `ffmpeg` and `pdfinfo`:

- JPEG: baseline grayscale, flat mid gray, an APP1 EXIF segment with IFD0 (make, model, date) and the EXIF IFD (date taken and digitized, offset, exposure, f-number, ISO, focal length, pixel size, lens).
- MP3: ID3v2.4 with UTF-8 text frames, then silent frames.
- FLAC: STREAMINFO, a Vorbis comment block and constant-zero frames with valid CRCs. The MD5 is left unset.
- PDF: 1.7 with blank A4 pages, an info dictionary and a correct xref table. Non-ASCII strings are UTF-16BE.

## Presets

`presets/schema-1.toml` uses every part kind and every change kind. It must load and save byte for byte for as long as the project exists (`cargo test -p namechanger-core --test preset`). Each schema bump adds `schema-N.toml` next to it.

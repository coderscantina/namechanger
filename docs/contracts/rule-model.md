# Rule model

Owned by Core. This contract defines how a rule list turns a file into a new name. `namechanger-core` implements it as pure functions; the app and the CLI never compose names themselves. Parameter names here are the keys of the [preset format](preset-format.md).

## The list reads like the name

A rule list has two sections:

1. **Parts**, top to bottom. Each part produces text. The new stem is the concatenation of all enabled parts in list order. Original Name is one of the parts: what stands above it comes before it, what stands below comes after.
2. **Whole name**, a short section after the parts. Its changes run on the composed stem, in list order.

The **Extension** part is always present and always last. It is not part of the stem. The final name is `stem` + `.` + `extension`, or just `stem` when the extension is empty.

Each part may carry **changes** nested under it. Nested changes run in order on that part's text only, before concatenation. A change never sees text from another part.

Rows can be disabled without being removed. Original Name can be disabled, so a name can be built entirely from metadata. A list with no enabled part that produces text is invalid (empty stem).

Separators are plain Text parts. There is no implicit separator.

### Evaluation

For each file, in display order:

1. Evaluate every enabled part to a string, using the file's original stem, extension, path and the metadata fields the list asks for.
2. Apply each part's nested changes in order.
3. Concatenate the parts to the stem. Apply Whole name changes in order.
4. Evaluate the Extension part and its nested changes.
5. Validate the result (see [rename plan](rename-plan.md#name-validation)).

The set of metadata fields a list needs is computed from the list alone, so the app loads only those.

### Original stem and extension

The extension is the text after the last dot, unless the name starts with that dot (`.zshrc` has no extension) or the user has added the file's double extension to the known list (`tar.gz`, `tar.bz2`, `tar.xz`, `tar.zst` by default). Folders and packages have an extension only when the user turns on "Treat folder suffix as extension". Packages keep their suffix by default (`Photos.photoslibrary`).

## Missing values

A metadata part whose field is missing for a file yields its `fallback` text (default empty) and marks the row as a warning: "No EXIF date". A warning never blocks Apply.

## Parts

| Part | Parameters | Output |
| --- | --- | --- |
| Text | `text` | The literal text |
| Original Name | none | The original stem |
| Date | `source` (`created`, `modified`, `added`, `exif.taken`, `now`), `format`, `fallback` | The date in the format. `added` is macOS only; on Linux it falls back. `now` is the time the preview started, the same for every file |
| Serializer | `start` (default 1), `step` (default 1), `padding` (minimum digits, default 0), `scope` (`list` or `folder`) | The file's number. With `folder` scope the count restarts in every parent folder. Numbers follow display order and skip filtered-out rows |
| EXIF Metadata | `field` (`taken`, `camera_make`, `camera_model`, `lens_model`, `iso`, `aperture`, `shutter`, `focal_length`, `width`, `height`), `format` for `taken`, `fallback` | `iso` as `400`, `aperture` as `f2.8`, `shutter` as `1-250` (slash is illegal), `focal_length` as `35mm` |
| Audio Metadata | `field` (`title`, `artist`, `album_artist`, `album`, `track`, `disc`, `year`, `genre`), `padding` for track and disc, `fallback` | The tag value |
| PDF Metadata | `field` (`title`, `author`, `subject`, `created`, `pages`), `format` for `created`, `fallback` | The info dictionary or XMP value |
| File Metadata | `field` (`size`, `kind`, `created`, `modified`, `added` on macOS), `format` for dates, `size_unit` (`auto`, `B`, `KB`, `MB`, `GB`), `fallback` | `size` as `1.2 MB` in `auto` |
| Smart Extract | `pattern` (built-in id or `custom`), `regex` when custom, `occurrence` (`first`, `last`), `fallback` | The matched token from the original stem |
| Hash | `algorithm` (`md5`, `sha1`, `sha256`, `sha512`, `crc32`), `length` (hex characters to keep, default all), `case` (`lower`, `upper`) | Hex digest of the file contents. Folders yield the fallback |
| Path Component | `level` (1 = parent folder, 2 = its parent, ...), or `relative = true` for the path from the import root joined by `separator`, `fallback` | The folder name |
| Extension | `mode` (`keep`, `set`, `remove`), `text` for `set` | The extension. Nested changes alter only the extension |

Date formats use readable tokens, not strftime: `YYYY`, `YY`, `MM`, `M`, `MMM` (localized short month), `MMMM`, `DD`, `D`, `HH`, `mm`, `ss`, `WW` (ISO week). Other characters are literal; text in single quotes is always literal. Times are local unless the format ends in `Z`.

### Smart Extract patterns

Built-in, each a named regex with a test table in core:

| Id | Matches | Example |
| --- | --- | --- |
| `date` | Any format Reformat Date recognizes | `2024-09-01`, `09.01.2024` |
| `episode` | `S01E02`, `s1e2`, `1x02` | `S01E02` |
| `track` | A leading track number | `07` in `07 - Song` |
| `version` | `v1.2.3`, `1.2`, `1.2.3-beta` | `v1.2.3` |
| `resolution` | `720p`, `1080p`, `2160p`, `4K`, `8K` | `1080p` |
| `counter` | Camera counters (`IMG_1234`, `DSC01234`, `PXL_...`) | `1234` |
| `year` | A standalone 19xx or 20xx | `1997` |

**Pick by example:** the user selects a span in one sample name. Core infers a regex from the span and its neighbours: digit runs become `\d+` (or `\d{n}` when every sample has the same width), letter runs stay literal when they are the same in the neighbours, the nearest literal character on each side anchors the match. The inferred regex is shown in the row, editable, and stored as `pattern = "custom"`. Inference is a pure function with a test table of sample names, selections and expected regexes.

## Changes

Each change takes the text it is given (a part's text, the stem in Whole name, or the extension) and returns new text.

| Change | Parameters | Behavior |
| --- | --- | --- |
| Find & Replace | `find`, `replace`, `occurrence` (`first`, `last`, `all`), `case_sensitive` (default false) | Literal match |
| Regular Expression | `pattern`, `replace` (`$1`, `${name}`), `case_sensitive` (default true) | `regex` crate syntax, all matches. An invalid pattern makes the row invalid and blocks Apply with the parser error |
| Insert | `text`, `at` (`start`, `end`, `index`, `before`, `after`), `index` (negative counts from the end), `match` for before and after | Inserts the text |
| Move | `select` (`range`, `match`, `regex`), `from`, `length`, `match` or `pattern`, `to` (`start`, `end`, `index`), `index` | Cuts the selected span and inserts it at the target. Nothing selected leaves the text unchanged |
| Text Transform | `case` (`upper`, `lower`, `capitalize`) | `capitalize` uppercases the first letter of every word and lowercases the rest. Word boundaries are Unicode word boundaries |
| Truncate | `keep` (`first`, `last`), `length` | Keeps the first or last N grapheme clusters |
| Remove Characters | switches `accents`, `punctuation`, `brackets`, `spaces`; `brackets_content` (default false) | `accents` strips combining marks after NFD decomposition and folds ligatures (`ß` to `ss`, `æ` to `ae`). `brackets` removes `()[]{}<>`, with their content when `brackets_content` is on. `spaces` removes all whitespace. Whitespace runs left behind by a removal collapse to one space, and the ends of the text are trimmed |
| Date (Reformat Date) | `from` (one or more detected formats), `to` (format) | Rewrites every date in the text that matches a `from` format into `to` |

All lengths and indices count grapheme clusters, never bytes.

### Reformat Date scan

The scan runs over the original stems of the whole batch and reports every candidate format with a count, for example "DD.MM.YYYY, 214 files" and "YYYYMMDD, 12 files". Formats checked: `YYYY-MM-DD`, `YYYY_MM_DD`, `YYYYMMDD`, `DD.MM.YYYY`, `DD.MM.YY`, `MM/DD/YYYY` (slash only appears in paths users paste), `DD-MM-YYYY`, `MM-DD-YYYY`, `YYYY-MM`, and month-name forms (`1 Sep 2024`, `Sep 1, 2024`) in English and German.

Ambiguous candidates (`09.01.2024` reads as DMY or MDY) are resolved by batch evidence: if any file in the group has a first number above 12, the group is DMY. If the batch cannot decide, the scan reports the ambiguity and the user picks. A candidate that is not a valid calendar date is not a match.

## Composition examples

These examples are acceptance tests for milestone 03.

| Original | Rules | Result |
| --- | --- | --- |
| `IMG_4821.JPG`, EXIF taken 2024-09-01 14:03, first file in its folder | Date `exif.taken` `YYYY-MM-DD`, Text ` `, Serializer `padding = 3` scope `folder`; Original Name disabled; Extension with Text Transform `lower` | `2024-09-01 001.jpg` |
| `Holiday Report 09.01.2024.pdf` | Original Name with Date change `from = DD.MM.YYYY` `to = YYYY-MM-DD` | `Holiday Report 2024-09-01.pdf` |
| `[Draft] Notes (v2).txt` | Original Name with Remove Characters `brackets`, `brackets_content` | `Notes.txt` |
| `track07 Song Name.flac`, tags artist "Café Tacvba", track 7 | Audio `artist`, Text ` - `, Audio `track` padding 2, Text ` `, Audio `title`; Whole name Remove Characters `accents` | `Cafe Tacvba - 07 Song Name.flac` |
| `Show.Name.S01E02.1080p.mkv` | Text `Show Name `, Smart Extract `episode`; Original Name disabled | `Show Name S01E02.mkv` |

# Rule model

Owned by Core. This contract defines how a rule list turns a file into a new name. `namechanger-core` implements it as pure functions; the app and the CLI never compose names themselves. Parameter names here are the keys of the [preset format](preset-format.md).

## The list reads like the name

A rule list has two sections:

1. **Parts**, top to bottom. Each part produces text. The new stem is the concatenation of all enabled parts in list order. Original Name is one of the parts: what stands above it comes before it, what stands below comes after.
2. **Whole name**, a short section after the parts. Its changes run on the composed stem, in list order.

The **Extension** part is always present and always last. It is not part of the stem. The final name is `stem` + `.` + `extension`, or just `stem` when the extension is empty.

Each part may carry **changes** nested under it. Nested changes run in order on that part's text only, before concatenation. A change never sees text from another part.

Rows can be disabled without being removed. Original Name can be disabled, so a name can be built entirely from metadata. A list with no enabled part that produces text is invalid (empty stem). A disabled Extension part keeps the original extension and skips its changes.

Separators are plain Text parts. There is no implicit separator.

### Evaluation

For each file, in display order:

1. Evaluate every enabled part to a string, using the file's original stem, extension, path and the metadata fields the list asks for.
2. Apply each part's nested changes in order.
3. Concatenate the parts to the stem. Apply Whole name changes in order.
4. Evaluate the Extension part and its nested changes.
5. Validate the result (see [rename plan](rename-plan.md#name-validation)).

The set of metadata fields a list needs is computed from the list alone, so the app loads only those. Dates and sizes the item itself carries (`modified`, `now`, `size`) need no field.

### Original stem and extension

The extension is the text after the last dot, unless the name starts with that dot (`.zshrc` has no extension), ends in it (`trailing dot.` has none, so the default list leaves it alone), or the user has added the file's double extension to the known list (`tar.gz`, `tar.bz2`, `tar.xz`, `tar.zst` by default, matched ignoring ASCII case). Folders have an extension only when the user turns on "Treat folder suffix as extension". Packages always split their suffix, so they keep it by default (`Photos.photoslibrary`). Symlinks split like files.

## Missing values

A metadata part whose field is missing for a file yields its `fallback` text (default empty) and marks the row as a warning: "No EXIF date". The same holds for every part that falls back: Hash on a folder, File `size` on a folder or package, Smart Extract without a match, Path Component without a folder at that level or below the import root. When the metadata of a file cannot be read at all, the row gets one "unreadable" warning instead of one per part. A warning never blocks Apply.

Warnings and conflicts are typed reasons in core (`Warning`, `Conflict` in `namechanger_core::row`); the front ends word and localize them.

## Parts

| Part | Parameters | Output |
| --- | --- | --- |
| Text | `text` | The literal text |
| Original Name | none | The original stem |
| Date | `source` (`created`, `modified`, `added`, `exif.taken`, `now`), `format`, `fallback` | The date in the format. `added` is macOS only; on Linux it falls back. `modified` comes from the item, `now` is the time the preview started, the same for every file |
| Serializer | `start` (default 1), `step` (default 1), `padding` (minimum digits, default 0), `scope` (`list` or `folder`) | The file's number. With `folder` scope the count restarts in every parent folder. Numbers follow display order and skip filtered-out rows: the caller passes only the rows shown. A negative number keeps its sign in front of the padding (`-07`) |
| EXIF Metadata | `field` (`taken`, `camera_make`, `camera_model`, `lens_model`, `iso`, `aperture`, `shutter`, `focal_length`, `width`, `height`), `format` for `taken`, `fallback` | `iso` as `400`, `aperture` as `f2.8`, `shutter` as `1-250` (slash is illegal), `focal_length` as `35mm`. For MP4 and MOV movies `taken` is Apple's `com.apple.quicktime.creationdate` (local time with its offset) when present, else the `mvhd` creation time (UTC) |
| Audio Metadata | `field` (`title`, `artist`, `album_artist`, `album`, `track`, `disc`, `year`, `genre`), `padding` for track and disc, `fallback` | The tag value |
| PDF Metadata | `field` (`title`, `author`, `subject`, `created`, `pages`), `format` for `created`, `fallback` | The info dictionary or XMP value |
| File Metadata | `field` (`size`, `kind`, `created`, `modified`, `added` on macOS), `format` for dates, `size_unit` (`auto`, `B`, `KB`, `MB`, `GB`), `fallback` | `size` as `1.2 MB` in `auto`: decimal units (1 KB = 1000 B) as Finder shows them, one decimal with a trailing `.0` dropped, bytes as `512 B`. `size` and `modified` come from the item. `kind` is the readable name (`namechanger_meta::kind_name` of the type identifier): the localized system name such as "PDF document" on macOS, a short English one on Linux. The identifier itself (UTI or MIME type, which the kind filter maps from) is the separate metadata field `Field::TypeId`, filled in the same lookup. Presets cannot name it |
| Smart Extract | `pattern` (built-in id or `custom`), `regex` when custom, `occurrence` (`first`, `last`), `fallback` | The matched token from the original stem |
| Hash | `algorithm` (`md5`, `sha1`, `sha256`, `sha512`, `crc32`), `length` (hex characters to keep from the start, default all), `case` (`lower`, `upper`), `fallback` | Hex digest of the file contents. Folders yield the fallback |
| Path Component | `level` (1 = parent folder, 2 = its parent, ...), or `relative = true` for the path from the import root joined by `separator` (default ` - `), `fallback` | The folder name. The relative path holds the folders below the import root, not the root itself. `level = 0` or a missing `level` without `relative` makes the row invalid |
| Extension | `mode` (`keep`, `set`, `remove`), `text` for `set` | The extension. Nested changes alter only the extension |

Date formats use readable tokens, not strftime: `YYYY`, `YY`, `MM`, `M`, `MMM` (localized short month), `MMMM`, `DD`, `D`, `HH`, `mm`, `ss`, `WW` (ISO week). At each position the longest token wins, so `MMMM` is never two `MM`. Other characters are literal; text in single quotes is always literal, and `''` is a quote. Times are local unless the format ends in an unquoted `Z`: then they are UTC and the `Z` is printed. Date fields without a `format` (`taken`, PDF `created`, file dates) use `YYYY-MM-DD`. Month names are English or German, by the app language; reading dates accepts both, plus `Sept` and `Mrz`. Reading `YY` puts 00 to 69 in the 2000s and 70 to 99 in the 1900s.

Numbers from metadata print without trailing zeros: `iso` and pixel sizes as integers, `aperture` and `focal_length` with at most one decimal. A shutter time of a second or more prints as seconds (`2`, `1.5`).

### Smart Extract patterns

Built-in, each a named regex with a test table in core. A built-in match never starts or ends inside a run of letters or digits (`XS01E02` has no episode; `year` only needs digits around it to differ, so `Café 2024` has one). `occurrence = "last"` takes the last match. A custom regex yields capture group 1 when it has one, else the whole match:

| Id | Matches | Example |
| --- | --- | --- |
| `date` | Any format Reformat Date recognizes | `2024-09-01`, `09.01.2024` |
| `episode` | `S01E02`, `s1e2`, `1x02` | `S01E02` |
| `track` | A leading track number of up to three digits, optionally after `track` | `07` in `07 - Song` and in `track07 Song` |
| `version` | `v1.2.3`, `1.2`, `1.2.3-beta`, but no date that `date` finds (`09.01.2024`, `01.02.24`) unless it starts with `v` | `v1.2.3` |
| `resolution` | `720p`, `1080p`, `2160p`, `4K`, `8K` | `1080p` |
| `counter` | The digits after a camera prefix (`IMG`, `DSC`, `DSCN`, `DSCF`, `PXL`, `MVI`, `VID`, `GOPR`, `DJI`, then an optional `_` or `-`) | `1234` in `IMG_1234`, `20240902` in `PXL_20240902_101500000` |
| `year` | A standalone 19xx or 20xx | `1997` |

**Pick by example:** the user selects a span in one sample name. Core infers a regex from the span and its neighbours: digit runs become `\d+` (or `\d{n}` when every sample has the same width), letter runs stay literal when they are the same in the neighbours (else `\p{L}+`), the nearest literal character on each side anchors the match. The inferred regex is shown in the row, editable, and stored as `pattern = "custom"`. Inference is a pure function with a test table of sample names, selections and expected regexes.

Precisely: the selection is a byte range in one sample, on character boundaries. The character just before and just after it is the anchor, escaped, or `^` and `$` at the ends of the name. The selection becomes capture group 1. Core tries four candidates from most to least specific (literal letters and `\d{n}`; literal letters and `\d+`; `\p{L}+` and `\d{n}`; `\p{L}+` and `\d+`) and takes the first that matches every sample, else the one that matches the most. Example: `IMG_1234` and `IMG_0042`, selecting `1234`, give `_(\d{4})$`.

## Changes

Each change takes the text it is given (a part's text, the stem in Whole name, or the extension) and returns new text.

| Change | Parameters | Behavior |
| --- | --- | --- |
| Find & Replace | `find`, `replace`, `occurrence` (`first`, `last`, `all`), `case_sensitive` (default false) | Literal match and literal replacement (`$1` stays `$1`). An empty `find` changes nothing |
| Regular Expression | `pattern`, `replace` (`$1`, `${name}`), `case_sensitive` (default true) | `regex` crate syntax, all matches. An invalid pattern makes the row invalid and blocks Apply with the parser error |
| Insert | `text`, `at` (`start`, `end`, `index`, `before`, `after`), `index` (negative counts from the end), `match` for before and after | Inserts the text. `index = n` inserts after `n` grapheme clusters, `-1` before the last one, clamped to the text. `before` and `after` use the first case-sensitive literal match; without one the text is unchanged |
| Move | `select` (`range`, `match`, `regex`), `from`, `length`, `match` or `pattern`, `to` (`start`, `end`, `index`), `index` | Cuts the selected span and inserts it at the target. `from` defaults to 0 and counts like Insert's `index`; `match` and `pattern` take the first match. The target `index` counts in the text after the cut. Nothing selected leaves the text unchanged |
| Text Transform | `case` (`upper`, `lower`, `capitalize`) | `capitalize` uppercases the first letter of every word and lowercases the rest. Word boundaries are Unicode word boundaries (UAX 29, so `IMG_4821` is one word and becomes `Img_4821`) |
| Truncate | `keep` (`first`, `last`), `length` | Keeps the first or last N grapheme clusters |
| Remove Characters | switches `accents`, `punctuation`, `brackets`, `spaces`; `brackets_content` (default false) | `accents` strips combining marks after NFD decomposition, folds `ß` to `ss`, `æ` to `ae`, `œ` to `oe`, `ø` to `o`, `ł` to `l`, `đ` to `d` (and their capitals), then recomposes to NFC. `brackets` removes `()[]{}<>`, with their content when `brackets_content` is on: a matched pair goes with what it encloses, nesting included, an unmatched bracket goes alone. `punctuation` removes Unicode category P; symbols such as `$`, `+`, `=` and `~` stay. `spaces` removes all whitespace. The switches run in that order: accents, brackets, punctuation, spaces. Then every whitespace run in the result collapses to one space and the ends are trimmed, whichever switches are on |
| Date (Reformat Date) | `from` (one or more detected formats), `to` (format) | Rewrites every date in the text that matches a `from` format into `to`. Matches follow the scan rules below. Where two `from` formats read the same span, the first listed wins. A `from` without a day (`YYYY-MM`) reads as the first of the month |
| Make unique | none | Whole name only. Appends ` 2`, ` 3`, ... before the extension to every name that clashes, see [rename plan](rename-plan.md#conflicts). It runs after every other Whole name change, wherever it stands |

All lengths and indices count grapheme clusters, never bytes.

A change that cannot run makes the rule list invalid: a regex that does not parse (with the parser's message), a parameter its mode needs that is missing (`index` for `at = "index"`, `match` for `before`, `length` for `select = "range"`, `text` for Extension `set`, `regex` for a custom Smart Extract), or Make unique nested under a part. The preview skips that row so the rest stays visible, and every row is a conflict until it is fixed. Disabled rows are never checked.

### Reformat Date scan

The scan runs over the original stems of the whole batch and reports every candidate format with a count, for example "DD.MM.YYYY, 214 files" and "YYYYMMDD, 12 files". Formats checked: `YYYY-MM-DD`, `YYYY_MM_DD`, `YYYYMMDD`, `DD.MM.YYYY`, `DD.MM.YY`, `MM/DD/YYYY` (slash only appears in paths users paste), `DD-MM-YYYY`, `MM-DD-YYYY`, `YYYY-MM`, and month-name forms (`1 Sep 2024`, `Sep 1, 2024`, `D MMMM YYYY`, `MMMM D, YYYY`) in English and German. Each day-first shape has its month-first twin, so `MM.DD.YYYY`, `MM.DD.YY` and `DD/MM/YYYY` are checked too.

A match never starts or ends inside a run of digits or letters (`120240901` holds no `YYYYMMDD`). At each position the longest match wins, so `2024-09-01` is one `YYYY-MM-DD`, not a `YYYY-MM`. A name counts once per format, however many dates it holds. Formats are listed most files first.

Ambiguous candidates (`09.01.2024` reads as DMY or MDY) are resolved by batch evidence: if any file in the group has a first number above 12, the group is DMY; if any has a second number above 12, it is MDY. The group is every name with the same shape (`NN.NN.YYYY`, `NN.NN.YY`, `NN-NN-YYYY`, `NN/NN/YYYY`). If the batch cannot decide, or has evidence both ways, the scan reports the ambiguity with the number of names that read both ways and the user picks. A candidate that is not a valid calendar date is not a match.

## Composition examples

These examples are acceptance tests for milestone 03.

| Original | Rules | Result |
| --- | --- | --- |
| `IMG_4821.JPG`, EXIF taken 2024-09-01 14:03, first file in its folder | Date `exif.taken` `YYYY-MM-DD`, Text ` `, Serializer `padding = 3` scope `folder`; Original Name disabled; Extension with Text Transform `lower` | `2024-09-01 001.jpg` |
| `Holiday Report 09.01.2024.pdf` | Original Name with Date change `from = DD.MM.YYYY` `to = YYYY-MM-DD` | `Holiday Report 2024-01-09.pdf` |
| `[Draft] Notes (v2).txt` | Original Name with Remove Characters `brackets`, `brackets_content` | `Notes.txt` |
| `track07 Song Name.flac`, tags artist "Café Tacvba", track 7, title "Song Name" | Audio `artist`, Text ` - `, Audio `track` padding 2, Text ` `, Audio `title`; Whole name Remove Characters `accents` | `Cafe Tacvba - 07 Song Name.flac` |
| `Show.Name.S01E02.1080p.mkv` | Text `Show Name `, Smart Extract `episode`; Original Name disabled | `Show Name S01E02.mkv` |

The tests live in `crates/namechanger-core/tests/compose.rs` (`contract_composition_examples`).

## Preview interface

Core exposes composition for the live preview and the CLI as pure functions in `namechanger_core`:

- `Composer::new(&RuleList)` compiles the list once: regexes, date formats and Smart Extract patterns. `errors()` lists the rows that cannot run, `fields()` the metadata fields to load (also `required_fields(&RuleList)`).
- `Composer::compose(items, &dyn MetadataSource, &Context)` returns one `RowResult` per item in the given order. It fetches only `fields()` per item and nothing for a name-only list; `NoMetadata` is the empty source. `Context` carries `now`, the time zone, the platform, the month-name language and the extension settings.
- `Composer::preview(items, source, &Folders, &Context)` adds Make unique and the conflicts between rows and with folder entries ([rename plan](rename-plan.md#conflicts)).
- `RowResult` has the new `name()` and `stem()`, `status()` (`Unchanged`, `Renamed`, `Warning`, `Conflict`, in rising precedence), `warnings()`, `conflicts()`, and `changed_old()` / `changed_new()`: the byte range between the common prefix and suffix of the old and new name, on grapheme boundaries, for highlighting.
- `scan(stems)` is the Reformat Date scan, `infer_pattern(samples, sample, selection)` the pick-by-example inference.

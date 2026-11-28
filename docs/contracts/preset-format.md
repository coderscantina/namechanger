# Preset format

Owned by Core. A preset is a rule list saved as TOML. The app, the CLI and the [journal](rename-plan.md#journal) header use the same format. Decision: [0006](../decisions/0006-versioned-toml-presets.md).

## Shape

```toml
schema = 1
name = "Photos by date"

[[part]]
kind = "date"
source = "exif.taken"
format = "YYYY-MM-DD"
fallback = "undated"

[[part]]
kind = "text"
text = " "

[[part]]
kind = "serializer"
start = 1
padding = 3
scope = "folder"

[[part]]
kind = "original"
enabled = false

[[part]]
kind = "extension"
mode = "keep"

  [[part.change]]
  kind = "transform"
  case = "lower"

[[whole]]
kind = "remove_characters"
accents = true
```

- `schema` is required. Version 1 is this document.
- `[[part]]` rows are in list order. Each has `kind` and the parameters of that part from the [rule model](rule-model.md#parts). `enabled` defaults to true.
- `[[part.change]]` rows are the changes nested under that part, in order.
- `[[whole]]` rows are the Whole name changes, in order.
- Exactly one `original` and one `extension` part. `extension` is the last part. A file missing either gets them added at their default positions (original first, extension last) on load.
- Kinds use snake case: `text`, `original`, `date`, `serializer`, `exif`, `audio`, `pdf`, `file`, `smart_extract`, `hash`, `path_component`, `extension`, and for changes `find_replace`, `regex`, `insert`, `move`, `transform`, `truncate`, `remove_characters`, `date`, and `make_unique` (Whole name only, no parameters).
- Unknown keys are an error with the line number, so typos don't silently change a rename. So are unknown kinds and values of the wrong type.
- A parameter with a default in the rule model may be left out. A parameter that only applies in some modes (`format` for date fields, `text` for `set`, `regex` for `custom`, `index` and `match` for their positions, `level`, `separator`) is optional. Every other parameter is required.
- Saving writes keys in the order of the rule model tables and leaves out keys that hold their default, so a saved preset is the shortest file that means the same rules.

## Versioning

Every change to this format bumps `schema` and adds a migration from the previous version in `namechanger-core`. Loading always migrates step by step to the current schema. Saving always writes the current schema. A preset with a newer schema than the build knows is refused with a message naming both versions.

Each schema version keeps a fixture preset under `fixtures/presets/` that must load and round-trip for as long as the project exists.

## Files

Presets live in `<data dir>/presets/<slug>.toml`, one file per preset, named after `name`. The CLI accepts any path to a preset file as well.

The slug is `name` in lowercase with every run of other characters than letters and digits turned into one `-` (`Photos by date` is `photos-by-date.toml`, an empty slug is `preset`). One store in `namechanger_fs::presets` lists, reads, saves, renames, duplicates, deletes, imports and exports them for the app and the CLI alike.

A preset gives the same names in the app and the CLI because both read the naming settings from `<data dir>/settings.toml` (`namechanger_fs::NamingSettings`): `double_extensions`, the list of double extensions kept whole, lowercase without the leading dot, defaulting to `tar.gz`, `tar.bz2`, `tar.xz`, `tar.zst`. The app keeps its own keys (theme, language, accent, import options) in the same file; the CLI ignores them and fails on a file that does not parse.

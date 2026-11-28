//! Composition: a rule list and a batch of items in, one [`RowResult`] per item out.
//!
//! [`Composer::new`] compiles the list once (regexes, date formats, Smart Extract patterns), so
//! a keystroke in the editor costs one compile and one pass over the batch.

use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::Write;
use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::changes::{Invalid, Op};
use crate::datefmt::{DateFormat, Locale};
use crate::item::{Item, ItemKind, Platform};
use crate::metadata::{
    AudioField, ExifField, Field, FileField, Metadata, MetadataError, MetadataSource, PdfField,
    Value,
};
use crate::names::{Extensions, validate_name};
use crate::plan::{Folders, check_conflicts};
use crate::row::{Conflict, RowResult, Warning};
use crate::rules::{
    Change, DateSource, Edge, ExtensionMode, HexCase, PartKind, RuleList, SerializerScope, SizeUnit,
};
use crate::smart::Extractor;

/// The default format of date fields that have none (`taken`, PDF `created`, file dates).
pub const DEFAULT_DATE_FORMAT: &str = "YYYY-MM-DD";
/// What joins the folders of a relative Path Component without a `separator`.
pub const DEFAULT_PATH_SEPARATOR: &str = " - ";

/// What a batch is composed against, beyond the rules and the items.
#[derive(Clone, Debug)]
pub struct Context {
    /// The time the preview started, for Date `now`. The same for every row.
    pub now: Timestamp,
    /// The zone dates are shown in, unless a format ends in `Z`.
    pub time_zone: TimeZone,
    pub platform: Platform,
    /// Language of month names in formatted dates.
    pub locale: Locale,
    pub extensions: Extensions,
}

impl Context {
    /// The current platform, English month names and the default extension settings.
    pub fn new(now: Timestamp, time_zone: TimeZone) -> Self {
        Self {
            now,
            time_zone,
            platform: Platform::current(),
            locale: Locale::En,
            extensions: Extensions::default(),
        }
    }
}

/// A metadata source with nothing in it, for name-only lists.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoMetadata;

impl MetadataSource for NoMetadata {
    fn fetch(&self, _: &Item, _: &[Field]) -> Result<Metadata, MetadataError> {
        Ok(Metadata::default())
    }
}

/// A row of the rule list that cannot run. Any error makes every row a conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleError {
    pub at: RuleAt,
    pub kind: RuleErrorKind,
}

/// Where a [`RuleError`] is, by index into [`RuleList::parts`] and the change lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleAt {
    /// The list as a whole.
    List,
    Part(usize),
    PartChange {
        part: usize,
        change: usize,
    },
    Whole(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleErrorKind {
    /// The `regex` crate's parser error, shown as is.
    InvalidRegex(String),
    /// A parameter the row's mode needs, by preset key (`index`, `match`, `text`, ...).
    Missing(&'static str),
    /// Path Component `level` is 0; levels start at 1, the parent folder.
    ZeroLevel,
    /// Make unique nested under a part.
    MakeUniqueInPart,
    /// No enabled part produces text, so every stem is empty.
    EmptyStem,
}

/// A compiled rule list.
#[derive(Clone, Debug)]
pub struct Composer {
    parts: Vec<CompiledPart>,
    extension: CompiledExtension,
    whole: Vec<Op>,
    make_unique: bool,
    folder_scope: bool,
    fields: Vec<Field>,
    errors: Vec<RuleError>,
}

#[derive(Clone, Debug)]
struct CompiledPart {
    source: Source,
    changes: Vec<Op>,
}

#[derive(Clone, Debug)]
struct CompiledExtension {
    mode: ExtensionMode,
    text: String,
    changes: Vec<Op>,
}

#[derive(Clone, Debug)]
enum Source {
    Text(String),
    Original,
    Date {
        when: When,
        format: DateFormat,
        fallback: String,
    },
    Serializer {
        start: i64,
        step: i64,
        padding: usize,
        folder: bool,
    },
    Field {
        field: Field,
        style: Style,
        fallback: String,
    },
    Size {
        unit: SizeUnit,
        fallback: String,
    },
    Smart {
        extractor: Extractor,
        occurrence: Edge,
        fallback: String,
    },
    Ancestor {
        level: usize,
        fallback: String,
    },
    Relative {
        separator: String,
        fallback: String,
    },
}

#[derive(Clone, Copy, Debug)]
enum When {
    Field(Field),
    Modified,
    Now,
}

#[derive(Clone, Copy, Debug)]
enum Style {
    Plain,
    Padded(usize),
    Aperture,
    Shutter,
    Focal,
    Hash { length: Option<usize>, upper: bool },
}

impl Composer {
    /// Compiles every enabled row. Rows that cannot run are listed in [`Composer::errors`] and
    /// skipped, so the preview still shows the rest.
    pub fn new(rules: &RuleList) -> Self {
        let mut errors = Vec::new();
        let mut parts = Vec::new();
        let mut extension = CompiledExtension {
            mode: ExtensionMode::Keep,
            text: String::new(),
            changes: Vec::new(),
        };
        let mut folder_scope = false;
        for (index, part) in rules.parts.iter().enumerate() {
            if let PartKind::Extension(ext) = &part.kind {
                if !part.enabled {
                    continue;
                }
                extension.mode = ext.mode;
                if ext.mode == ExtensionMode::Set {
                    match &ext.text {
                        Some(text) => extension.text.clone_from(text),
                        None => errors.push(RuleError {
                            at: RuleAt::Part(index),
                            kind: RuleErrorKind::Missing("text"),
                        }),
                    }
                }
                extension.changes = compile_changes(&part.changes, index, &mut errors);
                continue;
            }
            if !part.enabled {
                continue;
            }
            let source = match compile_source(&part.kind) {
                Ok(source) => source,
                Err(kind) => {
                    errors.push(RuleError {
                        at: RuleAt::Part(index),
                        kind,
                    });
                    continue;
                }
            };
            folder_scope |= matches!(source, Source::Serializer { folder: true, .. });
            parts.push(CompiledPart {
                source,
                changes: compile_changes(&part.changes, index, &mut errors),
            });
        }
        let producing = rules
            .parts
            .iter()
            .any(|part| part.enabled && !matches!(part.kind, PartKind::Extension(_)));
        if !producing {
            errors.push(RuleError {
                at: RuleAt::List,
                kind: RuleErrorKind::EmptyStem,
            });
        }
        let mut whole = Vec::new();
        let mut make_unique = false;
        for (index, change) in rules.whole.iter().enumerate() {
            if !change.enabled {
                continue;
            }
            match Op::compile(&change.kind) {
                Ok(Some(op)) => whole.push(op),
                Ok(None) => make_unique = true,
                Err(invalid) => errors.push(RuleError {
                    at: RuleAt::Whole(index),
                    kind: invalid.into(),
                }),
            }
        }
        Self {
            parts,
            extension,
            whole,
            make_unique,
            folder_scope,
            fields: required_fields(rules),
            errors,
        }
    }

    /// Rows that cannot run. Non-empty means every row is a conflict and Apply is blocked.
    pub fn errors(&self) -> &[RuleError] {
        &self.errors
    }

    /// The metadata fields the list reads, the same as [`required_fields`].
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Whether the list holds an enabled Make unique.
    pub fn makes_unique(&self) -> bool {
        self.make_unique
    }

    /// Composes the new names of `items`, given in display order without filtered-out rows,
    /// so the Serializer numbers what is shown. Fetches only [`Composer::fields`] per item, and
    /// nothing for a name-only list.
    ///
    /// Rows carry their warnings and the conflicts a row has on its own (invalid name, invalid
    /// rules). Conflicts between rows and with existing entries need the folders, see
    /// [`Composer::preview`].
    pub fn compose<T: Borrow<Item>>(
        &self,
        items: &[T],
        source: &dyn MetadataSource,
        context: &Context,
    ) -> Vec<RowResult> {
        let empty = Metadata::default();
        // Keyed by the raw bytes: hashing a `Path` walks its components.
        let mut per_folder: HashMap<&OsStr, usize> = HashMap::new();
        let mut current: Option<(&OsStr, usize)> = None;
        let mut stem = String::new();
        let mut scratch = String::new();
        let mut rows = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let item = item.borrow();
            let folder_index = if self.folder_scope {
                let parent = item.path.parent().map_or(OsStr::new(""), Path::as_os_str);
                match &mut current {
                    // Rows of one folder usually follow each other.
                    Some((folder, count)) if *folder == parent => {
                        *count += 1;
                        *count - 1
                    }
                    _ => {
                        if let Some((folder, count)) = current.take() {
                            per_folder.insert(folder, count);
                        }
                        let start = per_folder.get(parent).copied().unwrap_or(0);
                        current = Some((parent, start + 1));
                        start
                    }
                }
            } else {
                index
            };
            let mut warnings = Vec::new();
            let fetched;
            let (meta, unreadable) = if self.fields.is_empty() {
                (&empty, false)
            } else {
                match source.fetch(item, &self.fields) {
                    Ok(meta) => {
                        fetched = meta;
                        (&fetched, false)
                    }
                    Err(error) => {
                        warnings.push(Warning::Unreadable(error));
                        (&empty, true)
                    }
                }
            };
            let file_name = item.path.file_name().map(|n| n.to_string_lossy());
            let original = file_name.as_deref().unwrap_or("");
            let unicode = matches!(file_name, None | Some(Cow::Borrowed(_)));
            let (old_stem, old_ext) = context.extensions.split(original, item.kind);
            let input = Input {
                item,
                stem: old_stem,
                index,
                folder_index,
                meta,
                unreadable,
                context,
            };
            stem.clear();
            for part in &self.parts {
                if part.changes.is_empty() {
                    eval(&part.source, &input, &mut stem, &mut warnings);
                } else {
                    scratch.clear();
                    eval(&part.source, &input, &mut scratch, &mut warnings);
                    stem.push_str(&run_changes(&part.changes, &scratch, context.locale));
                }
            }
            let stem = run_changes(&self.whole, &stem, context.locale);
            let ext = match self.extension.mode {
                ExtensionMode::Keep => old_ext,
                ExtensionMode::Set => self.extension.text.as_str(),
                ExtensionMode::Remove => "",
            };
            let ext = run_changes(&self.extension.changes, ext, context.locale);
            let mut name = String::with_capacity(stem.len() + ext.len() + 1);
            name.push_str(&stem);
            if !ext.is_empty() {
                name.push('.');
                name.push_str(&ext);
            }
            let mut row = RowResult::new(name, stem.len(), original);
            row.warnings = warnings;
            if !unicode {
                row.conflicts.push(Conflict::NotUnicode);
            }
            if !self.errors.is_empty() {
                row.conflicts.push(Conflict::InvalidRules);
            }
            if row.renamed
                && let Err(error) = validate_name(&row.name, context.platform, &mut row.warnings)
            {
                row.conflicts.push(Conflict::InvalidName(error));
            }
            rows.push(row);
        }
        rows
    }

    /// [`Composer::compose`] plus Make unique and the conflicts between rows and with the
    /// entries in their folders: everything the live preview shows.
    pub fn preview<T: Borrow<Item>>(
        &self,
        items: &[T],
        source: &dyn MetadataSource,
        folders: &Folders,
        context: &Context,
    ) -> Vec<RowResult> {
        let mut rows = self.compose(items, source, context);
        check_conflicts(
            items,
            &mut rows,
            folders,
            self.make_unique,
            context.platform,
        );
        rows
    }
}

impl From<Invalid> for RuleErrorKind {
    fn from(invalid: Invalid) -> Self {
        match invalid {
            Invalid::Regex(message) => Self::InvalidRegex(message),
            Invalid::Missing(key) => Self::Missing(key),
        }
    }
}

fn compile_changes(changes: &[Change], part: usize, errors: &mut Vec<RuleError>) -> Vec<Op> {
    let mut ops = Vec::new();
    for (index, change) in changes.iter().enumerate() {
        if !change.enabled {
            continue;
        }
        let at = RuleAt::PartChange {
            part,
            change: index,
        };
        match Op::compile(&change.kind) {
            Ok(Some(op)) => ops.push(op),
            Ok(None) => errors.push(RuleError {
                at,
                kind: RuleErrorKind::MakeUniqueInPart,
            }),
            Err(invalid) => errors.push(RuleError {
                at,
                kind: invalid.into(),
            }),
        }
    }
    ops
}

fn date_format(format: Option<&String>) -> DateFormat {
    DateFormat::parse(format.map_or(DEFAULT_DATE_FORMAT, String::as_str))
}

fn compile_source(kind: &PartKind) -> Result<Source, RuleErrorKind> {
    Ok(match kind {
        PartKind::Text(part) => Source::Text(part.text.clone()),
        PartKind::Original => Source::Original,
        PartKind::Date(part) => Source::Date {
            when: match part.source {
                DateSource::Created => When::Field(Field::File(FileField::Created)),
                DateSource::Modified => When::Modified,
                DateSource::Added => When::Field(Field::File(FileField::Added)),
                DateSource::ExifTaken => When::Field(Field::Exif(ExifField::Taken)),
                DateSource::Now => When::Now,
            },
            format: DateFormat::parse(&part.format),
            fallback: part.fallback.clone(),
        },
        PartKind::Serializer(part) => Source::Serializer {
            start: part.start,
            step: part.step,
            padding: part.padding as usize,
            folder: part.scope == SerializerScope::Folder,
        },
        PartKind::Exif(part) => {
            let field = Field::Exif(part.field);
            if part.field == ExifField::Taken {
                Source::Date {
                    when: When::Field(field),
                    format: date_format(part.format.as_ref()),
                    fallback: part.fallback.clone(),
                }
            } else {
                let style = match part.field {
                    ExifField::Aperture => Style::Aperture,
                    ExifField::Shutter => Style::Shutter,
                    ExifField::FocalLength => Style::Focal,
                    _ => Style::Plain,
                };
                Source::Field {
                    field,
                    style,
                    fallback: part.fallback.clone(),
                }
            }
        }
        PartKind::Audio(part) => Source::Field {
            field: Field::Audio(part.field),
            style: match part.field {
                AudioField::Track | AudioField::Disc => Style::Padded(part.padding as usize),
                _ => Style::Plain,
            },
            fallback: part.fallback.clone(),
        },
        PartKind::Pdf(part) if part.field == PdfField::Created => Source::Date {
            when: When::Field(Field::Pdf(part.field)),
            format: date_format(part.format.as_ref()),
            fallback: part.fallback.clone(),
        },
        PartKind::Pdf(part) => Source::Field {
            field: Field::Pdf(part.field),
            style: Style::Plain,
            fallback: part.fallback.clone(),
        },
        PartKind::File(part) => {
            let fallback = part.fallback.clone();
            match part.field {
                FileField::Size => Source::Size {
                    unit: part.size_unit.unwrap_or(SizeUnit::Auto),
                    fallback,
                },
                FileField::Kind => Source::Field {
                    field: Field::File(FileField::Kind),
                    style: Style::Plain,
                    fallback,
                },
                FileField::Modified => Source::Date {
                    when: When::Modified,
                    format: date_format(part.format.as_ref()),
                    fallback,
                },
                field @ (FileField::Created | FileField::Added) => Source::Date {
                    when: When::Field(Field::File(field)),
                    format: date_format(part.format.as_ref()),
                    fallback,
                },
            }
        }
        PartKind::SmartExtract(part) => Source::Smart {
            extractor: match Extractor::builtin(part.pattern) {
                Some(extractor) => extractor,
                None => {
                    let source = part
                        .regex
                        .as_deref()
                        .ok_or(RuleErrorKind::Missing("regex"))?;
                    Extractor::custom(source)
                        .map_err(|error| RuleErrorKind::InvalidRegex(error.to_string()))?
                }
            },
            occurrence: part.occurrence,
            fallback: part.fallback.clone(),
        },
        PartKind::Hash(part) => Source::Field {
            field: Field::Hash(part.algorithm),
            style: Style::Hash {
                length: part.length.map(|n| n as usize),
                upper: part.case == HexCase::Upper,
            },
            fallback: part.fallback.clone(),
        },
        PartKind::PathComponent(part) if part.relative => Source::Relative {
            separator: part
                .separator
                .clone()
                .unwrap_or_else(|| DEFAULT_PATH_SEPARATOR.to_owned()),
            fallback: part.fallback.clone(),
        },
        PartKind::PathComponent(part) => match part.level {
            None => return Err(RuleErrorKind::Missing("level")),
            Some(0) => return Err(RuleErrorKind::ZeroLevel),
            Some(level) => Source::Ancestor {
                level: level as usize,
                fallback: part.fallback.clone(),
            },
        },
        PartKind::Extension(_) => unreachable!("the extension is compiled on its own"),
    })
}

/// The metadata fields a rule list reads, sorted, so the app loads only those. Dates from the
/// item itself (`modified`, `now`) and the size need no field.
pub fn required_fields(rules: &RuleList) -> Vec<Field> {
    let mut fields: Vec<Field> = rules
        .parts
        .iter()
        .filter(|part| part.enabled)
        .filter_map(|part| match &part.kind {
            PartKind::Date(part) => match part.source {
                DateSource::Created => Some(Field::File(FileField::Created)),
                DateSource::Added => Some(Field::File(FileField::Added)),
                DateSource::ExifTaken => Some(Field::Exif(ExifField::Taken)),
                DateSource::Modified | DateSource::Now => None,
            },
            PartKind::Exif(part) => Some(Field::Exif(part.field)),
            PartKind::Audio(part) => Some(Field::Audio(part.field)),
            PartKind::Pdf(part) => Some(Field::Pdf(part.field)),
            PartKind::File(part) => match part.field {
                FileField::Size | FileField::Modified => None,
                field => Some(Field::File(field)),
            },
            PartKind::Hash(part) => Some(Field::Hash(part.algorithm)),
            _ => None,
        })
        .collect();
    fields.sort();
    fields.dedup();
    fields
}

fn run_changes<'t>(ops: &[Op], text: &'t str, locale: Locale) -> Cow<'t, str> {
    let mut current = Cow::Borrowed(text);
    for op in ops {
        // A borrowed result is a slice of the input, so the same length means unchanged.
        let changed = match op.apply(&current, locale) {
            Cow::Owned(text) => Some(text),
            Cow::Borrowed(slice) if slice.len() != current.len() => Some(slice.to_owned()),
            Cow::Borrowed(_) => None,
        };
        if let Some(text) = changed {
            current = Cow::Owned(text);
        }
    }
    current
}

/// What one row is composed from.
struct Input<'a> {
    item: &'a Item,
    stem: &'a str,
    index: usize,
    folder_index: usize,
    meta: &'a Metadata,
    unreadable: bool,
    context: &'a Context,
}

impl Input<'_> {
    /// Writes the fallback and warns, unless the metadata was unreadable and already warned.
    fn missing(
        &self,
        warning: Warning,
        fallback: &str,
        out: &mut String,
        warnings: &mut Vec<Warning>,
    ) {
        out.push_str(fallback);
        if !(self.unreadable && matches!(warning, Warning::MissingField(_))) {
            warnings.push(warning);
        }
    }
}

fn eval(source: &Source, input: &Input<'_>, out: &mut String, warnings: &mut Vec<Warning>) {
    let context = input.context;
    match source {
        Source::Text(text) => out.push_str(text),
        Source::Original => out.push_str(input.stem),
        Source::Date {
            when,
            format,
            fallback,
        } => {
            let value = match when {
                When::Now => Some(Cow::Owned(Value::Timestamp(context.now))),
                When::Modified => Some(Cow::Owned(Value::Timestamp(input.item.modified))),
                When::Field(field) => input.meta.get(*field).map(Cow::Borrowed),
            };
            match (value.as_deref(), when) {
                (Some(Value::Timestamp(at)), _) => {
                    format.format_timestamp(*at, &context.time_zone, context.locale, out)
                }
                (Some(value), _) => push_value(value, Style::Plain, out),
                (None, When::Field(field)) => {
                    input.missing(Warning::MissingField(*field), fallback, out, warnings)
                }
                (None, _) => out.push_str(fallback),
            }
        }
        Source::Serializer {
            start,
            step,
            padding,
            folder,
        } => {
            let position = if *folder {
                input.folder_index
            } else {
                input.index
            };
            let position = i64::try_from(position).unwrap_or(i64::MAX);
            let number = start.saturating_add(step.saturating_mul(position));
            push_padded(number, *padding, out);
        }
        Source::Field {
            field,
            style,
            fallback,
        } => match input.meta.get(*field) {
            Some(value) => push_value(value, *style, out),
            None => input.missing(Warning::MissingField(*field), fallback, out, warnings),
        },
        Source::Size { unit, fallback } => match input.item.kind {
            ItemKind::Folder | ItemKind::Package => input.missing(
                Warning::MissingField(Field::File(FileField::Size)),
                fallback,
                out,
                warnings,
            ),
            ItemKind::File | ItemKind::Symlink => push_size(input.item.size, *unit, out),
        },
        Source::Smart {
            extractor,
            occurrence,
            fallback,
        } => match extractor.extract(input.stem, *occurrence) {
            Some(token) => out.push_str(token),
            None => input.missing(Warning::NoMatch, fallback, out, warnings),
        },
        Source::Ancestor { level, fallback } => {
            let folder = input
                .item
                .path
                .ancestors()
                .nth(*level)
                .and_then(Path::file_name);
            match folder {
                Some(name) => out.push_str(&name.to_string_lossy()),
                None => input.missing(Warning::NoFolder, fallback, out, warnings),
            }
        }
        Source::Relative {
            separator,
            fallback,
        } => {
            let below = input
                .item
                .path
                .parent()
                .and_then(|parent| parent.strip_prefix(&*input.item.root).ok())
                .filter(|below| !below.as_os_str().is_empty());
            match below {
                Some(below) => {
                    for (index, folder) in below.iter().enumerate() {
                        if index > 0 {
                            out.push_str(separator);
                        }
                        out.push_str(&folder.to_string_lossy());
                    }
                }
                None => input.missing(Warning::NoFolder, fallback, out, warnings),
            }
        }
    }
}

fn push_value(value: &Value, style: Style, out: &mut String) {
    match (value, style) {
        (Value::Text(text), Style::Hash { length, upper }) => {
            let text = match length {
                Some(n) if n < text.len() && text.is_char_boundary(n) => &text[..n],
                _ => text,
            };
            if upper {
                out.push_str(&text.to_ascii_uppercase());
            } else {
                out.push_str(&text.to_ascii_lowercase());
            }
        }
        (Value::Text(text), _) => out.push_str(text),
        (Value::Number(n), Style::Padded(width)) => push_padded(n.round() as i64, width, out),
        (Value::Number(n), Style::Aperture) => {
            out.push('f');
            push_number(*n, 1, out);
        }
        (Value::Number(n), Style::Shutter) if *n > 0.0 && *n < 1.0 => {
            out.push_str("1-");
            push_number((1.0 / n).round(), 0, out);
        }
        (Value::Number(n), Style::Focal) => {
            push_number(*n, 1, out);
            out.push_str("mm");
        }
        (Value::Number(n), _) => push_number(*n, 2, out),
        (Value::Timestamp(at), _) => {
            let _ = write!(out, "{at}");
        }
    }
}

/// Up to `decimals` decimals, trailing zeros dropped: `2.8`, `35`, `0.5`.
fn push_number(n: f64, decimals: usize, out: &mut String) {
    let start = out.len();
    let _ = write!(out, "{n:.decimals$}");
    if out[start..].contains('.') {
        let trimmed = out.trim_end_matches('0').trim_end_matches('.').len();
        out.truncate(trimmed);
    }
}

/// At least `width` digits, the sign in front: `007`, `-07`.
fn push_padded(n: i64, width: usize, out: &mut String) {
    if n < 0 {
        out.push('-');
    }
    let _ = write!(out, "{:0width$}", n.unsigned_abs());
}

/// Decimal units, as Finder shows them: `512 B`, `1.2 MB`.
fn push_size(bytes: u64, unit: SizeUnit, out: &mut String) {
    const UNITS: [(SizeUnit, &str); 4] = [
        (SizeUnit::B, "B"),
        (SizeUnit::KB, "KB"),
        (SizeUnit::MB, "MB"),
        (SizeUnit::GB, "GB"),
    ];
    let power = match unit {
        SizeUnit::Auto => {
            let mut power = 0;
            while power < 3 && bytes >= 1000u64.pow(power as u32 + 1) {
                power += 1;
            }
            power
        }
        unit => UNITS.iter().position(|(u, _)| *u == unit).unwrap_or(0),
    };
    if power == 0 {
        let _ = write!(out, "{bytes} B");
    } else {
        push_number(bytes as f64 / 1000f64.powi(power as i32), 1, out);
        out.push(' ');
        out.push_str(UNITS[power].1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(n: f64, decimals: usize) -> String {
        let mut out = String::new();
        push_number(n, decimals, &mut out);
        out
    }

    #[test]
    fn numbers_sizes_and_padding() {
        assert_eq!(number(2.8, 1), "2.8");
        assert_eq!(number(35.0, 1), "35");
        assert_eq!(number(400.0, 2), "400");
        assert_eq!(number(0.126, 2), "0.13");
        let size = |bytes, unit| {
            let mut out = String::new();
            push_size(bytes, unit, &mut out);
            out
        };
        assert_eq!(size(512, SizeUnit::Auto), "512 B");
        assert_eq!(size(1_234_567, SizeUnit::Auto), "1.2 MB");
        assert_eq!(size(1_000_000, SizeUnit::Auto), "1 MB");
        assert_eq!(size(5_000_000_000_000, SizeUnit::Auto), "5000 GB");
        assert_eq!(size(1_234_567, SizeUnit::KB), "1234.6 KB");
        assert_eq!(size(1_234_567, SizeUnit::B), "1234567 B");
        let padded = |n, width| {
            let mut out = String::new();
            push_padded(n, width, &mut out);
            out
        };
        assert_eq!(padded(7, 3), "007");
        assert_eq!(padded(-7, 2), "-07");
        assert_eq!(padded(1234, 2), "1234");
    }
}

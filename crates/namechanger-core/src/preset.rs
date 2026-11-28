//! Presets: a rule list saved as versioned TOML (preset format contract, decision 0006).

use std::ops::Range;

use serde::Serialize;
use serde::de::DeserializeOwned;
use toml::Spanned;
use toml::de::{DeTable, DeValue, ValueDeserializer};

use crate::rules::{Change, ChangeKind, Part, PartKind, RuleList};

/// The schema this build reads and writes.
pub const SCHEMA: u32 = 1;

/// Turns a schema `n` document into schema `n + 1`, at index `n - 1`. Every bump of [`SCHEMA`]
/// adds one, and loading runs them in order up to the current schema.
type Migration = fn(&mut toml::Table) -> Result<(), String>;
const MIGRATIONS: [Migration; SCHEMA as usize - 1] = [];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    /// Empty for a rule list that was never saved, as in a journal header.
    pub name: String,
    pub rules: RuleList,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PresetError {
    #[error("line {line}: {message}")]
    Invalid { line: usize, message: String },
    #[error(
        "the preset has schema {found}, this version of NameChanger reads up to schema {supported}"
    )]
    NewerSchema { found: i64, supported: u32 },
    #[error("migrating the preset from schema {from}: {message}")]
    Migration { from: u32, message: String },
}

impl Preset {
    /// Parses a preset of any known schema, migrating it to the current one. Parts missing
    /// Original Name or Extension get them added, original first and extension last.
    pub fn from_toml(source: &str) -> Result<Self, PresetError> {
        let doc = DeTable::parse(source).map_err(|error| toml_error(source, &error, 0..0))?;
        let doc_span = doc.span();
        let doc = doc.into_inner();
        let Some(schema) = doc.get("schema") else {
            return Err(invalid(source, doc_span.start, "missing `schema`"));
        };
        let found = match schema.get_ref() {
            DeValue::Integer(value) => i64::from_str_radix(value.as_str(), value.radix()).ok(),
            _ => None,
        };
        match found {
            Some(found) if found == i64::from(SCHEMA) => parse_current(source, doc),
            Some(found) if found > i64::from(SCHEMA) => Err(PresetError::NewerSchema {
                found,
                supported: SCHEMA,
            }),
            Some(found @ 1..) => migrate(source, found as u32),
            _ => Err(invalid(
                source,
                schema.span().start,
                "`schema` must be a positive integer",
            )),
        }
    }

    /// Writes the current schema with keys in contract order, leaving out keys at their default.
    pub fn to_toml(&self) -> String {
        #[derive(Serialize)]
        struct File<'a> {
            schema: u32,
            #[serde(skip_serializing_if = "str::is_empty")]
            name: &'a str,
            #[serde(rename = "part")]
            parts: &'a [Part],
            #[serde(rename = "whole", skip_serializing_if = "<[_]>::is_empty")]
            whole: &'a [Change],
        }
        let file = File {
            schema: SCHEMA,
            name: &self.name,
            parts: &self.rules.parts,
            whole: &self.rules.whole,
        };
        toml::to_string(&file).expect("a rule list holds only TOML-representable values")
    }
}

fn migrate(source: &str, from: u32) -> Result<Preset, PresetError> {
    let error = |message: String| PresetError::Migration { from, message };
    let mut table: toml::Table =
        toml::from_str(source).map_err(|e| error(e.message().to_owned()))?;
    for migration in &MIGRATIONS[from as usize - 1..] {
        migration(&mut table).map_err(error)?;
    }
    table.insert("schema".into(), toml::Value::Integer(SCHEMA.into()));
    let migrated = toml::to_string(&table).map_err(|e| error(e.to_string()))?;
    Preset::from_toml(&migrated).map_err(|e| error(e.to_string()))
}

fn parse_current(source: &str, doc: DeTable<'_>) -> Result<Preset, PresetError> {
    let mut preset = Preset {
        name: String::new(),
        rules: RuleList {
            parts: Vec::new(),
            whole: Vec::new(),
        },
    };
    let mut part_lines = Vec::new();
    for (key, value) in doc {
        match key.get_ref().as_ref() {
            "schema" => {}
            "name" => preset.name = deserialize(source, value)?,
            "part" => {
                for row in rows(source, value)? {
                    part_lines.push(line_of(source, row.span().start));
                    preset.rules.parts.push(part(source, row)?);
                }
            }
            "whole" => {
                for row in rows(source, value)? {
                    preset.rules.whole.push(change(source, row)?);
                }
            }
            other => {
                return Err(invalid(
                    source,
                    key.span().start,
                    format!("unknown key `{other}`"),
                ));
            }
        }
    }
    complete_parts(&mut preset.rules.parts, &part_lines)?;
    Ok(preset)
}

/// Checks there is at most one Original Name and one Extension, the Extension last, and adds
/// missing ones at their default positions.
fn complete_parts(parts: &mut Vec<Part>, lines: &[usize]) -> Result<(), PresetError> {
    let position =
        |wanted: fn(&PartKind) -> bool, name: &str| -> Result<Option<usize>, PresetError> {
            let mut found = parts
                .iter()
                .enumerate()
                .filter(|(_, part)| wanted(&part.kind))
                .map(|(i, _)| i);
            let first = found.next();
            match found.next() {
                Some(second) => Err(PresetError::Invalid {
                    line: lines[second],
                    message: format!("a second {name} part"),
                }),
                None => Ok(first),
            }
        };
    let original = position(|kind| matches!(kind, PartKind::Original), "original")?;
    let extension = position(|kind| matches!(kind, PartKind::Extension(_)), "extension")?;
    match extension {
        Some(index) if index + 1 != parts.len() => {
            return Err(PresetError::Invalid {
                line: lines[index],
                message: "the extension part must be the last part".into(),
            });
        }
        Some(_) => {}
        None => parts.push(Part::new(PartKind::Extension(
            crate::rules::ExtensionPart::keep(),
        ))),
    }
    if original.is_none() {
        parts.insert(0, Part::new(PartKind::Original));
    }
    Ok(())
}

/// The tables of an array of tables.
fn rows<'i>(
    source: &str,
    value: Spanned<DeValue<'i>>,
) -> Result<Vec<Spanned<DeValue<'i>>>, PresetError> {
    let span = value.span();
    match value.into_inner() {
        DeValue::Array(rows) if rows.iter().all(|row| row.get_ref().is_table()) => {
            Ok(rows.into_iter().collect())
        }
        _ => Err(invalid(source, span.start, "expected an array of tables")),
    }
}

/// A row split into its `kind`, its `enabled` flag and the rest, its parameters.
struct Row<'i> {
    kind: Spanned<String>,
    enabled: bool,
    span: Range<usize>,
    rest: DeTable<'i>,
}

impl<'i> Row<'i> {
    fn take(source: &str, row: Spanned<DeValue<'i>>) -> Result<Self, PresetError> {
        let span = row.span();
        let DeValue::Table(mut rest) = row.into_inner() else {
            return Err(invalid(source, span.start, "expected a table"));
        };
        let kind = match rest.remove("kind") {
            Some(kind) => {
                let kind_span = kind.span();
                Spanned::new(kind_span, deserialize::<String>(source, kind)?)
            }
            None => return Err(invalid(source, span.start, "missing `kind`")),
        };
        let enabled = match rest.remove("enabled") {
            Some(enabled) => deserialize(source, enabled)?,
            None => true,
        };
        Ok(Self {
            kind,
            enabled,
            span,
            rest,
        })
    }

    /// Removes a nested array of tables.
    fn take_rows(
        &mut self,
        source: &str,
        key: &str,
    ) -> Result<Vec<Spanned<DeValue<'i>>>, PresetError> {
        self.rest
            .remove(key)
            .map(|value| rows(source, value))
            .unwrap_or(Ok(Vec::new()))
    }

    /// The remaining keys as the parameters of `kind`. Unknown keys fail on their own line.
    fn params<T: DeserializeOwned>(&mut self, source: &str) -> Result<T, PresetError> {
        let rest = std::mem::take(&mut self.rest);
        deserialize(
            source,
            Spanned::new(self.span.clone(), DeValue::Table(rest)),
        )
    }

    fn unknown_kind(&self, source: &str) -> PresetError {
        invalid(
            source,
            self.kind.span().start,
            format!("unknown kind `{}`", self.kind.get_ref()),
        )
    }
}

fn part(source: &str, row: Spanned<DeValue<'_>>) -> Result<Part, PresetError> {
    let mut row = Row::take(source, row)?;
    let changes = row
        .take_rows(source, "change")?
        .into_iter()
        .map(|row| change(source, row))
        .collect::<Result<_, _>>()?;
    let kind = match row.kind.get_ref().as_str() {
        "text" => PartKind::Text(row.params(source)?),
        "original" => {
            row.params::<NoParams>(source)?;
            PartKind::Original
        }
        "date" => PartKind::Date(row.params(source)?),
        "serializer" => PartKind::Serializer(row.params(source)?),
        "exif" => PartKind::Exif(row.params(source)?),
        "audio" => PartKind::Audio(row.params(source)?),
        "pdf" => PartKind::Pdf(row.params(source)?),
        "file" => PartKind::File(row.params(source)?),
        "smart_extract" => PartKind::SmartExtract(row.params(source)?),
        "hash" => PartKind::Hash(row.params(source)?),
        "path_component" => PartKind::PathComponent(row.params(source)?),
        "extension" => PartKind::Extension(row.params(source)?),
        _ => return Err(row.unknown_kind(source)),
    };
    Ok(Part {
        kind,
        enabled: row.enabled,
        changes,
    })
}

fn change(source: &str, row: Spanned<DeValue<'_>>) -> Result<Change, PresetError> {
    let mut row = Row::take(source, row)?;
    let kind = match row.kind.get_ref().as_str() {
        "find_replace" => ChangeKind::FindReplace(row.params(source)?),
        "regex" => ChangeKind::Regex(row.params(source)?),
        "insert" => ChangeKind::Insert(row.params(source)?),
        "move" => ChangeKind::Move(row.params(source)?),
        "transform" => ChangeKind::Transform(row.params(source)?),
        "truncate" => ChangeKind::Truncate(row.params(source)?),
        "remove_characters" => ChangeKind::RemoveCharacters(row.params(source)?),
        "date" => ChangeKind::Date(row.params(source)?),
        "make_unique" => {
            row.params::<NoParams>(source)?;
            ChangeKind::MakeUnique
        }
        _ => return Err(row.unknown_kind(source)),
    };
    Ok(Change {
        kind,
        enabled: row.enabled,
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NoParams {}

fn deserialize<T: DeserializeOwned>(
    source: &str,
    value: Spanned<DeValue<'_>>,
) -> Result<T, PresetError> {
    let span = value.span();
    T::deserialize(ValueDeserializer::from(value)).map_err(|error| toml_error(source, &error, span))
}

/// A toml error at its own span, or at `fallback` when it has none.
fn toml_error(source: &str, error: &toml::de::Error, fallback: Range<usize>) -> PresetError {
    let offset = error.span().unwrap_or(fallback).start;
    invalid(source, offset, error.message())
}

fn invalid(source: &str, offset: usize, message: impl Into<String>) -> PresetError {
    PresetError::Invalid {
        line: line_of(source, offset),
        message: message.into(),
    }
}

fn line_of(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset.min(source.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

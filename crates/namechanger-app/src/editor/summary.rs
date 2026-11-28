//! Words for rules: the name of every kind, the label of every option, and the one-line
//! summary a collapsed row shows ("Date taken, YYYY-MM-DD").

use namechanger_core::metadata::HashAlgorithm;
use namechanger_core::rules::{
    DateSource, Edge, ExtensionMode, HexCase, InsertAt, MoveSelect, MoveTo, Occurrence,
    SerializerScope, SizeUnit, SmartPattern, TextCase,
};
use namechanger_core::{ChangeKind, Field, PartKind};

use super::catalog::{ChangeKindId, PartKindId};
use crate::fields;
use crate::i18n::{Key, Language};

/// The kind's name as the editor heads its form.
pub fn part_name(kind: &PartKind) -> Key {
    match kind {
        PartKind::Text(_) => PartKindId::Text.name(),
        PartKind::Original => Key::RuleOriginal,
        PartKind::Date(_) => PartKindId::Date.name(),
        PartKind::Serializer(_) => PartKindId::Serializer.name(),
        PartKind::Exif(_) => PartKindId::Exif.name(),
        PartKind::Audio(_) => PartKindId::Audio.name(),
        PartKind::Pdf(_) => PartKindId::Pdf.name(),
        PartKind::File(_) => PartKindId::File.name(),
        PartKind::SmartExtract(_) => PartKindId::SmartExtract.name(),
        PartKind::Hash(_) => PartKindId::Hash.name(),
        PartKind::PathComponent(_) => PartKindId::PathComponent.name(),
        PartKind::Extension(_) => Key::RuleExtension,
    }
}

pub fn change_name(kind: &ChangeKind) -> Key {
    match kind {
        ChangeKind::FindReplace(_) => ChangeKindId::FindReplace.name(),
        ChangeKind::Regex(_) => ChangeKindId::Regex.name(),
        ChangeKind::Insert(_) => ChangeKindId::Insert.name(),
        ChangeKind::Move(_) => ChangeKindId::Move.name(),
        ChangeKind::Transform(_) => ChangeKindId::Transform.name(),
        ChangeKind::Truncate(_) => ChangeKindId::Truncate.name(),
        ChangeKind::RemoveCharacters(_) => ChangeKindId::RemoveCharacters.name(),
        ChangeKind::Date(_) => ChangeKindId::ReformatDate.name(),
        ChangeKind::MakeUnique => ChangeKindId::MakeUnique.name(),
    }
}

pub fn date_source(source: DateSource) -> Key {
    match source {
        DateSource::Created => Key::SourceCreated,
        DateSource::Modified => Key::SourceModified,
        DateSource::Added => Key::SourceAdded,
        DateSource::ExifTaken => Key::SourceTaken,
        DateSource::Now => Key::SourceNow,
    }
}

pub fn smart_pattern(pattern: SmartPattern) -> Key {
    match pattern {
        SmartPattern::Date => Key::PatternDate,
        SmartPattern::Episode => Key::PatternEpisode,
        SmartPattern::Track => Key::PatternTrack,
        SmartPattern::Version => Key::PatternVersion,
        SmartPattern::Resolution => Key::PatternResolution,
        SmartPattern::Counter => Key::PatternCounter,
        SmartPattern::Year => Key::PatternYear,
        SmartPattern::Custom => Key::PatternCustom,
    }
}

pub fn occurrence(occurrence: Occurrence) -> Key {
    match occurrence {
        Occurrence::First => Key::OptFirst,
        Occurrence::Last => Key::OptLast,
        Occurrence::All => Key::OptAll,
    }
}

pub fn edge(edge: Edge) -> Key {
    match edge {
        Edge::First => Key::OptFirst,
        Edge::Last => Key::OptLast,
    }
}

pub fn scope(scope: SerializerScope) -> Key {
    match scope {
        SerializerScope::List => Key::OptScopeList,
        SerializerScope::Folder => Key::OptScopeFolder,
    }
}

pub fn text_case(case: TextCase) -> Key {
    match case {
        TextCase::Upper => Key::OptUpper,
        TextCase::Lower => Key::OptLower,
        TextCase::Capitalize => Key::OptCapitalize,
    }
}

pub fn hex_case(case: HexCase) -> Key {
    match case {
        HexCase::Lower => Key::OptHexLower,
        HexCase::Upper => Key::OptHexUpper,
    }
}

pub fn insert_at(at: InsertAt) -> Key {
    match at {
        InsertAt::Start => Key::OptStart,
        InsertAt::End => Key::OptEnd,
        InsertAt::Index => Key::OptIndex,
        InsertAt::Before => Key::OptBefore,
        InsertAt::After => Key::OptAfter,
    }
}

pub fn move_select(select: MoveSelect) -> Key {
    match select {
        MoveSelect::Range => Key::OptRange,
        MoveSelect::Match => Key::OptMatch,
        MoveSelect::Regex => Key::OptPattern,
    }
}

pub fn move_to(to: MoveTo) -> Key {
    match to {
        MoveTo::Start => Key::OptStart,
        MoveTo::End => Key::OptEnd,
        MoveTo::Index => Key::OptIndex,
    }
}

pub fn extension_mode(mode: ExtensionMode) -> Key {
    match mode {
        ExtensionMode::Keep => Key::OptKeep,
        ExtensionMode::Set => Key::OptSet,
        ExtensionMode::Remove => Key::OptRemove,
    }
}

/// Units are the same in every language, only "Automatic" is a word.
pub fn size_unit(unit: SizeUnit, language: Language) -> &'static str {
    match unit {
        SizeUnit::Auto => language.text(Key::OptAuto),
        SizeUnit::B => "B",
        SizeUnit::KB => "KB",
        SizeUnit::MB => "MB",
        SizeUnit::GB => "GB",
    }
}

pub fn algorithm(algorithm: HashAlgorithm) -> Key {
    fields::label(Field::Hash(algorithm))
}

/// `“text”`, so spaces at either end show.
fn quoted(text: &str) -> String {
    format!("\u{201c}{text}\u{201d}")
}

fn join(pieces: Vec<String>) -> String {
    pieces.join(", ")
}

/// The one line a collapsed part row shows.
pub fn part(kind: &PartKind, language: Language) -> String {
    let t = |key| language.text(key).to_owned();
    match kind {
        PartKind::Text(text) if text.text.is_empty() => t(Key::SumTextEmpty),
        PartKind::Text(text) => quoted(&text.text),
        PartKind::Original => t(Key::RuleOriginal),
        PartKind::Date(date) => join(vec![t(date_source(date.source)), date.format.clone()]),
        PartKind::Serializer(serial) => {
            let mut pieces =
                vec![language.fill(Key::SumSerializer, &[("start", &serial.start.to_string())])];
            if serial.step != 1 {
                pieces.push(language.fill(Key::SumStep, &[("step", &serial.step.to_string())]));
            }
            if serial.padding > 1 {
                pieces
                    .push(language.fill(Key::SumDigits, &[("count", &serial.padding.to_string())]));
            }
            if serial.scope == SerializerScope::Folder {
                pieces.push(t(Key::SumPerFolder));
            }
            join(pieces)
        }
        PartKind::Exif(exif) => field(Field::Exif(exif.field), exif.format.as_deref(), 0, language),
        PartKind::Audio(audio) => field(Field::Audio(audio.field), None, audio.padding, language),
        PartKind::Pdf(pdf) => field(Field::Pdf(pdf.field), pdf.format.as_deref(), 0, language),
        PartKind::File(file) => {
            let mut line = field(Field::File(file.field), file.format.as_deref(), 0, language);
            if let Some(unit) = file.size_unit.filter(|unit| *unit != SizeUnit::Auto) {
                line = join(vec![line, size_unit(unit, language).to_owned()]);
            }
            line
        }
        PartKind::SmartExtract(smart) => {
            let mut pieces = vec![match (&smart.pattern, &smart.regex) {
                (SmartPattern::Custom, Some(regex)) if !regex.is_empty() => regex.clone(),
                (pattern, _) => t(smart_pattern(*pattern)),
            }];
            if smart.occurrence == Edge::Last {
                pieces.push(t(Key::SumLastMatch));
            }
            join(pieces)
        }
        PartKind::Hash(hash) => {
            let mut pieces = vec![t(algorithm(hash.algorithm))];
            if let Some(length) = hash.length {
                pieces.push(language.fill(Key::SumCharacters, &[("count", &length.to_string())]));
            }
            if hash.case == HexCase::Upper {
                pieces.push(t(Key::OptHexUpper));
            }
            join(pieces)
        }
        PartKind::PathComponent(path) => match path.level {
            _ if path.relative => t(Key::SumRelativePath),
            Some(1) => t(Key::SumParentFolder),
            Some(level) => language.fill(Key::SumFolderUp, &[("level", &level.to_string())]),
            None => t(Key::SumParentFolder),
        },
        PartKind::Extension(ext) => match ext.mode {
            ExtensionMode::Keep => t(Key::RuleExtension),
            ExtensionMode::Set => language.fill(
                Key::SumExtensionSet,
                &[("text", &quoted(ext.text.as_deref().unwrap_or_default()))],
            ),
            ExtensionMode::Remove => t(Key::SumExtensionRemove),
        },
    }
}

/// A metadata field with its date format or padding.
fn field(field: Field, format: Option<&str>, padding: u32, language: Language) -> String {
    let mut pieces = vec![language.text(fields::label(field)).to_owned()];
    if let Some(format) = format {
        pieces.push(format.to_owned());
    }
    if padding > 1 {
        pieces.push(language.fill(Key::SumDigits, &[("count", &padding.to_string())]));
    }
    join(pieces)
}

/// The one line a collapsed change row shows.
pub fn change(kind: &ChangeKind, language: Language) -> String {
    let t = |key| language.text(key).to_owned();
    match kind {
        ChangeKind::FindReplace(find) if find.find.is_empty() => t(Key::SumFindEmpty),
        ChangeKind::FindReplace(find) => language.fill(
            Key::SumFindReplace,
            &[
                ("find", &quoted(&find.find)),
                ("replace", &quoted(&find.replace)),
            ],
        ),
        ChangeKind::Regex(regex) if regex.pattern.is_empty() => t(Key::SumRegexEmpty),
        ChangeKind::Regex(regex) => language.fill(
            Key::SumFindReplace,
            &[
                ("find", &regex.pattern),
                ("replace", &quoted(&regex.replace)),
            ],
        ),
        ChangeKind::Insert(insert) => {
            let at = match insert.at {
                InsertAt::Start => t(Key::SumAtStart),
                InsertAt::End => t(Key::SumAtEnd),
                InsertAt::Index => language.fill(
                    Key::SumAtIndex,
                    &[("index", &insert.index.unwrap_or(0).to_string())],
                ),
                InsertAt::Before => language.fill(
                    Key::SumBefore,
                    &[(
                        "text",
                        &quoted(insert.match_text.as_deref().unwrap_or_default()),
                    )],
                ),
                InsertAt::After => language.fill(
                    Key::SumAfter,
                    &[(
                        "text",
                        &quoted(insert.match_text.as_deref().unwrap_or_default()),
                    )],
                ),
            };
            language.fill(
                Key::SumInsert,
                &[("text", &quoted(&insert.text)), ("at", &at)],
            )
        }
        ChangeKind::Move(movement) => {
            let what = match movement.select {
                MoveSelect::Range => language.fill(
                    Key::SumCharactersFrom,
                    &[
                        ("count", &movement.length.unwrap_or(0).to_string()),
                        ("from", &movement.from.unwrap_or(0).to_string()),
                    ],
                ),
                MoveSelect::Match => quoted(movement.match_text.as_deref().unwrap_or_default()),
                MoveSelect::Regex => movement.pattern.clone().unwrap_or_default(),
            };
            let to = match movement.to {
                MoveTo::Start => t(Key::SumAtStart),
                MoveTo::End => t(Key::SumAtEnd),
                MoveTo::Index => language.fill(
                    Key::SumAtIndex,
                    &[("index", &movement.index.unwrap_or(0).to_string())],
                ),
            };
            language.fill(Key::SumMove, &[("what", &what), ("to", &to)])
        }
        ChangeKind::Transform(transform) => t(text_case(transform.case)),
        ChangeKind::Truncate(truncate) => language.fill(
            match truncate.keep {
                Edge::First => Key::SumKeepFirst,
                Edge::Last => Key::SumKeepLast,
            },
            &[("count", &truncate.length.to_string())],
        ),
        ChangeKind::RemoveCharacters(remove) => {
            let mut chosen = Vec::new();
            if remove.accents {
                chosen.push(t(Key::SumAccents));
            }
            if remove.brackets {
                chosen.push(t(if remove.brackets_content {
                    Key::SumBracketsContent
                } else {
                    Key::SumBrackets
                }));
            }
            if remove.punctuation {
                chosen.push(t(Key::SumPunctuation));
            }
            if remove.spaces {
                chosen.push(t(Key::SumSpaces));
            }
            if chosen.is_empty() {
                t(Key::SumRemoveNothing)
            } else {
                language.fill(Key::SumRemove, &[("what", &join(chosen))])
            }
        }
        ChangeKind::Date(date) if date.from.is_empty() => t(Key::SumReformatEmpty),
        ChangeKind::Date(date) => language.fill(
            Key::SumReformat,
            &[("from", &date.from.join(", ")), ("to", &date.to)],
        ),
        ChangeKind::MakeUnique => t(Key::RuleMakeUnique),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_core::metadata::ExifField;
    use namechanger_core::rules::{ExifPart, RemoveCharacters, SerializerPart};

    #[test]
    fn summaries_read_as_one_line() {
        let en = Language::En;
        let taken = PartKind::Exif(ExifPart {
            field: ExifField::Taken,
            format: Some("YYYY-MM-DD".into()),
            fallback: String::new(),
        });
        assert_eq!(part(&taken, en), "Date taken, YYYY-MM-DD");
        let serial = PartKind::Serializer(SerializerPart {
            start: 1,
            step: 1,
            padding: 3,
            scope: SerializerScope::Folder,
        });
        assert_eq!(part(&serial, en), "Number from 1, 3 digits, per folder");
        let remove = ChangeKind::RemoveCharacters(RemoveCharacters {
            brackets: true,
            brackets_content: true,
            ..RemoveCharacters::default()
        });
        assert_eq!(change(&remove, en), "Remove brackets with content");
    }
}

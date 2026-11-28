//! Everything the add-rule search offers: every part and change with the parameters a new row
//! starts with, and every metadata field as a ready part. The search matches localized names
//! and keywords by prefix, word prefix, substring and finally letters in order.

use namechanger_core::metadata::{ExifField, FileField, HashAlgorithm};
use namechanger_core::rules::{
    AudioPart, DatePart, DateSource, Edge, ExifPart, FilePart, FindReplace, HashPart, HexCase,
    Insert, InsertAt, Move, MoveSelect, MoveTo, Occurrence, PathComponentPart, PdfPart,
    ReformatDate, RegexReplace, RemoveCharacters, SerializerPart, SerializerScope, SizeUnit,
    SmartExtractPart, SmartPattern, TextCase, TextPart, Transform, Truncate,
};
use namechanger_core::{ChangeKind, Field, PartKind};

use crate::fields::{self, GROUPS};
use crate::i18n::{Key, Language};

/// The date format a new date starts with.
pub const DEFAULT_FORMAT: &str = "YYYY-MM-DD";

/// A row the search can add.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Offer {
    Part(PartKindId),
    Change(ChangeKindId),
    Field(Field),
}

/// The parts a user can add. Original Name and the Extension are always there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKindId {
    Text,
    Date,
    Serializer,
    Exif,
    Audio,
    Pdf,
    File,
    SmartExtract,
    Hash,
    PathComponent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKindId {
    FindReplace,
    Regex,
    Insert,
    Move,
    Transform,
    Truncate,
    RemoveCharacters,
    ReformatDate,
    MakeUnique,
}

const PARTS: [PartKindId; 10] = [
    PartKindId::Text,
    PartKindId::Date,
    PartKindId::Serializer,
    PartKindId::Exif,
    PartKindId::Audio,
    PartKindId::Pdf,
    PartKindId::File,
    PartKindId::SmartExtract,
    PartKindId::Hash,
    PartKindId::PathComponent,
];

const CHANGES: [ChangeKindId; 9] = [
    ChangeKindId::FindReplace,
    ChangeKindId::Regex,
    ChangeKindId::Insert,
    ChangeKindId::Move,
    ChangeKindId::Transform,
    ChangeKindId::Truncate,
    ChangeKindId::RemoveCharacters,
    ChangeKindId::ReformatDate,
    ChangeKindId::MakeUnique,
];

impl PartKindId {
    pub fn name(self) -> Key {
        match self {
            Self::Text => Key::RuleText,
            Self::Date => Key::RuleDate,
            Self::Serializer => Key::RuleSerializer,
            Self::Exif => Key::RuleExif,
            Self::Audio => Key::RuleAudio,
            Self::Pdf => Key::RulePdf,
            Self::File => Key::RuleFile,
            Self::SmartExtract => Key::RuleSmartExtract,
            Self::Hash => Key::RuleHash,
            Self::PathComponent => Key::RulePathComponent,
        }
    }

    fn keywords(self) -> Key {
        match self {
            Self::Text => Key::WordsText,
            Self::Date => Key::WordsDate,
            Self::Serializer => Key::WordsSerializer,
            Self::Exif => Key::WordsExif,
            Self::Audio => Key::WordsAudio,
            Self::Pdf => Key::WordsPdf,
            Self::File => Key::WordsFile,
            Self::SmartExtract => Key::WordsSmartExtract,
            Self::Hash => Key::WordsHash,
            Self::PathComponent => Key::WordsPathComponent,
        }
    }

    /// A new part of this kind with the parameters it starts with.
    pub fn new_part(self) -> PartKind {
        match self {
            Self::Text => PartKind::Text(TextPart {
                text: String::new(),
            }),
            Self::Date => PartKind::Date(DatePart {
                source: DateSource::Modified,
                format: DEFAULT_FORMAT.into(),
                fallback: String::new(),
            }),
            Self::Serializer => PartKind::Serializer(SerializerPart {
                start: 1,
                step: 1,
                padding: 0,
                scope: SerializerScope::List,
            }),
            Self::Exif => part_for_field(Field::Exif(ExifField::Taken)),
            Self::Audio => {
                part_for_field(Field::Audio(namechanger_core::metadata::AudioField::Title))
            }
            Self::Pdf => part_for_field(Field::Pdf(namechanger_core::metadata::PdfField::Title)),
            Self::File => part_for_field(Field::File(FileField::Size)),
            Self::SmartExtract => PartKind::SmartExtract(SmartExtractPart {
                pattern: SmartPattern::Date,
                regex: None,
                occurrence: Edge::First,
                fallback: String::new(),
            }),
            Self::Hash => part_for_field(Field::Hash(HashAlgorithm::Sha256)),
            Self::PathComponent => PartKind::PathComponent(PathComponentPart {
                level: Some(1),
                relative: false,
                separator: None,
                fallback: String::new(),
            }),
        }
    }
}

impl ChangeKindId {
    pub fn name(self) -> Key {
        match self {
            Self::FindReplace => Key::RuleFindReplace,
            Self::Regex => Key::RuleRegex,
            Self::Insert => Key::RuleInsert,
            Self::Move => Key::RuleMove,
            Self::Transform => Key::RuleTransform,
            Self::Truncate => Key::RuleTruncate,
            Self::RemoveCharacters => Key::RuleRemoveCharacters,
            Self::ReformatDate => Key::RuleReformatDate,
            Self::MakeUnique => Key::RuleMakeUnique,
        }
    }

    fn keywords(self) -> Key {
        match self {
            Self::FindReplace => Key::WordsFindReplace,
            Self::Regex => Key::WordsRegex,
            Self::Insert => Key::WordsInsert,
            Self::Move => Key::WordsMove,
            Self::Transform => Key::WordsTransform,
            Self::Truncate => Key::WordsTruncate,
            Self::RemoveCharacters => Key::WordsRemoveCharacters,
            Self::ReformatDate => Key::WordsReformatDate,
            Self::MakeUnique => Key::WordsMakeUnique,
        }
    }

    pub fn new_change(self) -> ChangeKind {
        match self {
            Self::FindReplace => ChangeKind::FindReplace(FindReplace {
                find: String::new(),
                replace: String::new(),
                occurrence: Occurrence::All,
                case_sensitive: false,
            }),
            Self::Regex => ChangeKind::Regex(RegexReplace {
                pattern: String::new(),
                replace: String::new(),
                case_sensitive: true,
            }),
            Self::Insert => ChangeKind::Insert(Insert {
                text: String::new(),
                at: InsertAt::End,
                index: None,
                match_text: None,
            }),
            Self::Move => ChangeKind::Move(Move {
                select: MoveSelect::Match,
                from: None,
                length: None,
                match_text: Some(String::new()),
                pattern: None,
                to: MoveTo::End,
                index: None,
            }),
            Self::Transform => ChangeKind::Transform(Transform {
                case: TextCase::Lower,
            }),
            Self::Truncate => ChangeKind::Truncate(Truncate {
                keep: Edge::First,
                length: 20,
            }),
            Self::RemoveCharacters => ChangeKind::RemoveCharacters(RemoveCharacters::default()),
            Self::ReformatDate => ChangeKind::Date(ReformatDate {
                from: Vec::new(),
                to: DEFAULT_FORMAT.into(),
            }),
            Self::MakeUnique => ChangeKind::MakeUnique,
        }
    }
}

/// The part that shows a metadata field, as the inspector's "+" adds it.
pub fn part_for_field(field: Field) -> PartKind {
    match field {
        Field::Exif(field) => PartKind::Exif(ExifPart {
            field,
            format: (field == ExifField::Taken).then(|| DEFAULT_FORMAT.into()),
            fallback: String::new(),
        }),
        Field::Audio(field) => PartKind::Audio(AudioPart {
            field,
            padding: if matches!(
                field,
                namechanger_core::metadata::AudioField::Track
                    | namechanger_core::metadata::AudioField::Disc
            ) {
                2
            } else {
                0
            },
            fallback: String::new(),
        }),
        Field::Pdf(field) => PartKind::Pdf(PdfPart {
            field,
            format: (field == namechanger_core::metadata::PdfField::Created)
                .then(|| DEFAULT_FORMAT.into()),
            fallback: String::new(),
        }),
        Field::File(field) => PartKind::File(FilePart {
            field,
            format: matches!(
                field,
                FileField::Created | FileField::Modified | FileField::Added
            )
            .then(|| DEFAULT_FORMAT.into()),
            size_unit: (field == FileField::Size).then_some(SizeUnit::Auto),
            fallback: String::new(),
        }),
        Field::Hash(algorithm) => PartKind::Hash(HashPart {
            algorithm,
            length: Some(8),
            case: HexCase::Lower,
            fallback: String::new(),
        }),
        Field::TypeId => part_for_field(Field::File(FileField::Kind)),
    }
}

impl Offer {
    pub fn name(self, language: Language) -> &'static str {
        language.text(match self {
            Self::Part(kind) => kind.name(),
            Self::Change(kind) => kind.name(),
            Self::Field(field) => fields::label(field),
        })
    }

    /// The one-word meta on the right of the result: Part, Change, or the field's group.
    pub fn meta(self) -> Key {
        match self {
            Self::Part(_) => Key::OfferPart,
            Self::Change(_) => Key::OfferChange,
            Self::Field(field) => GROUPS
                .iter()
                .find(|(_, fields)| fields.contains(&field))
                .map_or(Key::OfferPart, |(group, _)| *group),
        }
    }

    fn keywords(self, language: Language) -> &'static str {
        match self {
            Self::Part(kind) => language.text(kind.keywords()),
            Self::Change(kind) => language.text(kind.keywords()),
            Self::Field(_) => "",
        }
    }
}

/// Every offer: the kinds first, then the fields.
fn offers() -> impl Iterator<Item = Offer> {
    PARTS
        .into_iter()
        .map(Offer::Part)
        .chain(CHANGES.into_iter().map(Offer::Change))
        .chain(
            GROUPS
                .iter()
                .flat_map(|(_, fields)| fields.iter().copied().map(Offer::Field)),
        )
}

/// The offers matching `query`, best first. An empty query lists the parts and changes.
pub fn search(query: &str, language: Language) -> Vec<Offer> {
    let query = fold(query.trim());
    if query.is_empty() {
        return offers()
            .filter(|offer| !matches!(offer, Offer::Field(_)))
            .collect();
    }
    let mut scored: Vec<(u8, usize, Offer)> = offers()
        .enumerate()
        .filter_map(|(order, offer)| {
            let name = fold(offer.name(language));
            let words = fold(offer.keywords(language));
            score(&query, &name, &words).map(|score| (score, order, offer))
        })
        .collect();
    scored.sort_by_key(|(score, order, _)| (*score, *order));
    scored.into_iter().map(|(_, _, offer)| offer).collect()
}

/// Lower score is better; `None` is no match.
fn score(query: &str, name: &str, words: &str) -> Option<u8> {
    let word_prefix = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| word.starts_with(query))
    };
    if name.starts_with(query) {
        Some(0)
    } else if word_prefix(name) {
        Some(1)
    } else if name.contains(query) {
        Some(2)
    } else if word_prefix(words) {
        Some(3)
    } else if words.contains(query) {
        Some(4)
    } else if in_order(query, name) {
        Some(5)
    } else {
        None
    }
}

/// Whether every character of `query` appears in `text` in order.
fn in_order(query: &str, text: &str) -> bool {
    let mut text = text.chars();
    query.chars().all(|q| text.any(|c| c == q))
}

/// Lowercase with the common accents and umlauts folded, so "groß" finds "gross" and back.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            'é' | 'è' | 'ê' => out.push('e'),
            'á' | 'à' => out.push('a'),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_core::metadata::AudioField;

    #[test]
    fn an_empty_query_lists_every_kind() {
        let all = search("", Language::En);
        assert_eq!(all.len(), PARTS.len() + CHANGES.len());
    }

    #[test]
    fn names_beat_keywords_and_prefixes_beat_substrings() {
        let found = search("re", Language::En);
        assert_eq!(found.first(), Some(&Offer::Change(ChangeKindId::Regex)));
        let found = search("upper", Language::En);
        assert_eq!(found.first(), Some(&Offer::Change(ChangeKindId::Transform)));
        let found = search("artist", Language::En);
        assert_eq!(
            found.first(),
            Some(&Offer::Field(Field::Audio(AudioField::Artist)))
        );
    }

    #[test]
    fn german_names_and_folded_letters_match() {
        let found = search("grossbuch", Language::De);
        assert_eq!(found.first(), Some(&Offer::Change(ChangeKindId::Transform)));
        let found = search("Aufnahmedatum", Language::De);
        assert_eq!(
            found.first(),
            Some(&Offer::Field(Field::Exif(ExifField::Taken)))
        );
    }

    #[test]
    fn letters_in_order_match_last() {
        assert_eq!(score("fnr", "find and replace", ""), Some(5));
        assert_eq!(score("xyz", "find and replace", ""), None);
    }
}

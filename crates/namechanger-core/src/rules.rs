//! The rule list from the rule model contract. Field names are the preset keys.
//!
//! Parameters with a default in the contract use it and are left out of a saved preset when
//! they hold it. Parameters that only apply in some modes (`format` for dates, `text` for
//! `set`) are `Option`. Everything else is required.

use serde::{Deserialize, Serialize};

use crate::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};

/// Parts top to bottom, then the Whole name changes. Exactly one Original Name part and one
/// Extension part, the Extension last.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleList {
    pub parts: Vec<Part>,
    pub whole: Vec<Change>,
}

impl RuleList {
    /// Adds Make unique to the Whole name section, once.
    pub fn add_make_unique(&mut self) {
        let present = self
            .whole
            .iter()
            .any(|change| change.enabled && change.kind == ChangeKind::MakeUnique);
        if !present {
            self.whole.push(Change::new(ChangeKind::MakeUnique));
        }
    }
}

impl Default for RuleList {
    /// The list a new window starts with: the original name and the extension, unchanged.
    fn default() -> Self {
        Self {
            parts: vec![
                Part::new(PartKind::Original),
                Part::new(PartKind::Extension(ExtensionPart::keep())),
            ],
            whole: Vec::new(),
        }
    }
}

/// One row of the parts section with the changes nested under it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    #[serde(flatten)]
    pub kind: PartKind,
    #[serde(skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(rename = "change", skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
}

impl Part {
    /// An enabled part without changes.
    pub fn new(kind: PartKind) -> Self {
        Self {
            kind,
            enabled: true,
            changes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartKind {
    Text(TextPart),
    Original,
    Date(DatePart),
    Serializer(SerializerPart),
    Exif(ExifPart),
    Audio(AudioPart),
    Pdf(PdfPart),
    File(FilePart),
    SmartExtract(SmartExtractPart),
    Hash(HashPart),
    PathComponent(PathComponentPart),
    Extension(ExtensionPart),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextPart {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatePart {
    pub source: DateSource,
    pub format: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateSource {
    Created,
    Modified,
    /// macOS only. On Linux the part yields its fallback.
    Added,
    #[serde(rename = "exif.taken")]
    ExifTaken,
    /// The time the preview started, the same for every file.
    Now,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerializerPart {
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub start: i64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub step: i64,
    /// Minimum digits.
    #[serde(default, skip_serializing_if = "is_default")]
    pub padding: u32,
    pub scope: SerializerScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerializerScope {
    /// One count across the whole list.
    List,
    /// The count restarts in every parent folder.
    Folder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExifPart {
    pub field: ExifField,
    /// Date format for `taken`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPart {
    pub field: AudioField,
    /// Minimum digits for `track` and `disc`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub padding: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfPart {
    pub field: PdfField,
    /// Date format for `created`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilePart {
    pub field: FileField,
    /// Date format for `created`, `modified` and `added`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Unit for `size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_unit: Option<SizeUnit>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SizeUnit {
    /// The largest unit that keeps the number at 1 or more, as `1.2 MB`.
    #[serde(rename = "auto")]
    Auto,
    B,
    KB,
    MB,
    GB,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmartExtractPart {
    pub pattern: SmartPattern,
    /// The pattern when `pattern` is `custom`, in `regex` crate syntax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    pub occurrence: Edge,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

/// The built-in Smart Extract patterns, or a custom regex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartPattern {
    Date,
    Episode,
    Track,
    Version,
    Resolution,
    Counter,
    Year,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HashPart {
    pub algorithm: HashAlgorithm,
    /// Hex characters to keep. `None` keeps the whole digest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    pub case: HexCase,
    /// What folders and unreadable files yield.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HexCase {
    Lower,
    Upper,
}

/// One ancestor folder by `level`, or with `relative` the path from the import root.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathComponentPart {
    /// 1 is the parent folder, 2 its parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub relative: bool,
    /// Joins the folders of a `relative` path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fallback: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionPart {
    pub mode: ExtensionMode,
    /// The new extension for `set`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl ExtensionPart {
    /// Keeps the original extension.
    pub fn keep() -> Self {
        Self {
            mode: ExtensionMode::Keep,
            text: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionMode {
    Keep,
    Set,
    Remove,
}

/// A change nested under a part, or in the Whole name section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    #[serde(flatten)]
    pub kind: ChangeKind,
    #[serde(skip_serializing_if = "is_true")]
    pub enabled: bool,
}

impl Change {
    pub fn new(kind: ChangeKind) -> Self {
        Self {
            kind,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChangeKind {
    FindReplace(FindReplace),
    Regex(RegexReplace),
    Insert(Insert),
    Move(Move),
    Transform(Transform),
    Truncate(Truncate),
    RemoveCharacters(RemoveCharacters),
    /// Reformat Date.
    Date(ReformatDate),
    /// Appends ` 2`, ` 3`, ... before the extension to every name that clashes with an earlier
    /// row or an entry that stays in the folder. Whole name only; it runs after every other
    /// Whole name change, wherever it stands.
    MakeUnique,
}

/// Literal find and replace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindReplace {
    pub find: String,
    pub replace: String,
    pub occurrence: Occurrence,
    #[serde(default, skip_serializing_if = "is_default")]
    pub case_sensitive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Occurrence {
    First,
    Last,
    All,
}

/// Replaces every match of a `regex` crate pattern. `replace` takes `$1` and `${name}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegexReplace {
    pub pattern: String,
    pub replace: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub case_sensitive: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    pub text: String,
    pub at: InsertAt,
    /// Grapheme index for `index`, negative counts from the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<i64>,
    /// The literal text for `before` and `after`.
    #[serde(rename = "match", default, skip_serializing_if = "Option::is_none")]
    pub match_text: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertAt {
    Start,
    End,
    Index,
    Before,
    After,
}

/// Cuts the selected span and inserts it at the target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub select: MoveSelect,
    /// Grapheme index where a `range` starts, negative counts from the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<i64>,
    /// Graphemes in a `range`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    /// The literal text for `match`.
    #[serde(rename = "match", default, skip_serializing_if = "Option::is_none")]
    pub match_text: Option<String>,
    /// The pattern for `regex`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    pub to: MoveTo,
    /// Grapheme index for `to = "index"`, negative counts from the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveSelect {
    Range,
    Match,
    Regex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveTo {
    Start,
    End,
    Index,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    pub case: TextCase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCase {
    Upper,
    Lower,
    /// Uppercases the first letter of every word and lowercases the rest.
    Capitalize,
}

/// Keeps the first or last `length` grapheme clusters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Truncate {
    pub keep: Edge,
    pub length: u32,
}

/// First or last, for Smart Extract matches and Truncate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    First,
    Last,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveCharacters {
    #[serde(default, skip_serializing_if = "is_default")]
    pub accents: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub punctuation: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub brackets: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spaces: bool,
    /// With `brackets`, also removes what the brackets enclose.
    #[serde(default, skip_serializing_if = "is_default")]
    pub brackets_content: bool,
}

/// Rewrites every date matching one of the `from` formats into `to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReformatDate {
    pub from: Vec<String>,
    pub to: String,
}

fn one() -> i64 {
    1
}

fn yes() -> bool {
    true
}

fn is_one(value: &i64) -> bool {
    *value == 1
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

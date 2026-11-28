//! Metadata fields, their values, and the source that reads them. Core defines the contract,
//! `namechanger-meta` implements it, tests use a double.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::item::Item;

/// Every metadata field a rule can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Exif(ExifField),
    Audio(AudioField),
    Pdf(PdfField),
    File(FileField),
    /// Hex digest of the file contents.
    Hash(HashAlgorithm),
    /// The type identifier behind `file.kind` (a UTI on macOS, a MIME type on Linux). Text. The
    /// kind filter maps from it. Presets cannot name it; `FileField::Kind` is the readable name.
    TypeId,
}

/// Values: `taken` is a timestamp, `camera_make`, `camera_model` and `lens_model` are text,
/// the rest are numbers (`shutter` in seconds, `focal_length` in mm, `aperture` as the f-number).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExifField {
    Taken,
    CameraMake,
    CameraModel,
    LensModel,
    Iso,
    Aperture,
    Shutter,
    FocalLength,
    Width,
    Height,
}

/// Values: `track`, `disc` and `year` are numbers, the rest text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioField {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Track,
    Disc,
    Year,
    Genre,
}

/// Values: `created` is a timestamp, `pages` a number, the rest text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfField {
    Title,
    Author,
    Subject,
    Created,
    Pages,
}

/// Values: `size` is a number of bytes, `kind` the readable, localized name as text ("PDF document"), the dates timestamps.
/// `added` is macOS only and missing on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileField {
    Size,
    Kind,
    Created,
    Modified,
    Added,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HashAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Crc32,
}

/// A field's value. Times without a zone (EXIF without an offset) are read in the system time zone.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Timestamp(Timestamp),
}

/// The values read for one item. A field that is missing has no entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata(Vec<(Field, Value)>);

impl Metadata {
    pub fn get(&self, field: Field) -> Option<&Value> {
        self.0
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, value)| value)
    }

    /// Sets a field, replacing an earlier value.
    pub fn insert(&mut self, field: Field, value: Value) {
        match self.0.iter_mut().find(|(f, _)| *f == field) {
            Some(entry) => entry.1 = value,
            None => self.0.push((field, value)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Field, &Value)> {
        self.0.iter().map(|(field, value)| (*field, value))
    }
}

impl FromIterator<(Field, Value)> for Metadata {
    fn from_iter<I: IntoIterator<Item = (Field, Value)>>(iter: I) -> Self {
        let mut metadata = Self::default();
        for (field, value) in iter {
            metadata.insert(field, value);
        }
        metadata
    }
}

/// The item could not be read at all, for example permission denied.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct MetadataError(pub String);

/// Reads metadata fields of items. Shared across preview threads, so implementations cache
/// behind interior mutability and a fetch for cached fields is cheap.
pub trait MetadataSource: Send + Sync {
    /// Reads only `fields` of `item`. A field the file lacks is left out of the result, which
    /// the rule turns into its fallback and a warning. `Err` means nothing could be read.
    fn fetch(&self, item: &Item, fields: &[Field]) -> Result<Metadata, MetadataError>;
}

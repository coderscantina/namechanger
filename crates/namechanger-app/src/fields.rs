//! Words for what core and meta report: metadata field labels and values, and the reasons a
//! row warns or blocks.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};
use namechanger_core::{Conflict, Field, NameError, Value, Warning};

use crate::i18n::{Key, Language};

/// The inspector's groups, in the order it shows them, with every field of each.
pub const GROUPS: [(Key, &[Field]); 5] = [
    (
        Key::GroupFile,
        &[
            Field::File(FileField::Size),
            Field::File(FileField::Kind),
            Field::File(FileField::Created),
            Field::File(FileField::Modified),
            Field::File(FileField::Added),
        ],
    ),
    (
        Key::GroupExif,
        &[
            Field::Exif(ExifField::Taken),
            Field::Exif(ExifField::CameraMake),
            Field::Exif(ExifField::CameraModel),
            Field::Exif(ExifField::LensModel),
            Field::Exif(ExifField::Iso),
            Field::Exif(ExifField::Aperture),
            Field::Exif(ExifField::Shutter),
            Field::Exif(ExifField::FocalLength),
            Field::Exif(ExifField::Width),
            Field::Exif(ExifField::Height),
        ],
    ),
    (
        Key::GroupAudio,
        &[
            Field::Audio(AudioField::Title),
            Field::Audio(AudioField::Artist),
            Field::Audio(AudioField::AlbumArtist),
            Field::Audio(AudioField::Album),
            Field::Audio(AudioField::Track),
            Field::Audio(AudioField::Disc),
            Field::Audio(AudioField::Year),
            Field::Audio(AudioField::Genre),
        ],
    ),
    (
        Key::GroupPdf,
        &[
            Field::Pdf(PdfField::Title),
            Field::Pdf(PdfField::Author),
            Field::Pdf(PdfField::Subject),
            Field::Pdf(PdfField::Created),
            Field::Pdf(PdfField::Pages),
        ],
    ),
    (
        Key::GroupHash,
        &[
            Field::Hash(HashAlgorithm::Md5),
            Field::Hash(HashAlgorithm::Sha1),
            Field::Hash(HashAlgorithm::Sha256),
            Field::Hash(HashAlgorithm::Sha512),
            Field::Hash(HashAlgorithm::Crc32),
        ],
    ),
];

pub fn label(field: Field) -> Key {
    match field {
        Field::File(field) => match field {
            FileField::Size => Key::FieldSize,
            FileField::Kind => Key::FieldKind,
            FileField::Created => Key::FieldCreated,
            FileField::Modified => Key::FieldModified,
            FileField::Added => Key::FieldAdded,
        },
        Field::Exif(field) => match field {
            ExifField::Taken => Key::FieldTaken,
            ExifField::CameraMake => Key::FieldCameraMake,
            ExifField::CameraModel => Key::FieldCameraModel,
            ExifField::LensModel => Key::FieldLensModel,
            ExifField::Iso => Key::FieldIso,
            ExifField::Aperture => Key::FieldAperture,
            ExifField::Shutter => Key::FieldShutter,
            ExifField::FocalLength => Key::FieldFocalLength,
            ExifField::Width => Key::FieldWidth,
            ExifField::Height => Key::FieldHeight,
        },
        Field::Audio(field) => match field {
            AudioField::Title => Key::FieldTitle,
            AudioField::Artist => Key::FieldArtist,
            AudioField::AlbumArtist => Key::FieldAlbumArtist,
            AudioField::Album => Key::FieldAlbum,
            AudioField::Track => Key::FieldTrack,
            AudioField::Disc => Key::FieldDisc,
            AudioField::Year => Key::FieldYear,
            AudioField::Genre => Key::FieldGenre,
        },
        Field::Pdf(field) => match field {
            PdfField::Title => Key::FieldTitle,
            PdfField::Author => Key::FieldAuthor,
            PdfField::Subject => Key::FieldSubject,
            PdfField::Created => Key::FieldCreated,
            PdfField::Pages => Key::FieldPages,
        },
        Field::Hash(algorithm) => match algorithm {
            HashAlgorithm::Md5 => Key::FieldMd5,
            HashAlgorithm::Sha1 => Key::FieldSha1,
            HashAlgorithm::Sha256 => Key::FieldSha256,
            HashAlgorithm::Sha512 => Key::FieldSha512,
            HashAlgorithm::Crc32 => Key::FieldCrc32,
        },
        Field::TypeId => Key::FieldKind,
    }
}

/// A value as the inspector shows it: units where the field has one, dates in local time,
/// decimals with the language's separator.
pub fn value(field: Field, value: &Value, language: Language) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Timestamp(at) => date(*at),
        Value::Number(number) => {
            let number = *number;
            match field {
                Field::File(FileField::Size) => size(number as u64, language),
                Field::Exif(ExifField::Aperture) => format!("f/{}", decimal(number, language)),
                Field::Exif(ExifField::FocalLength) => {
                    format!("{} mm", decimal(number, language))
                }
                Field::Exif(ExifField::Shutter) if number > 0. && number < 1. => {
                    format!("1/{} s", (1. / number).round())
                }
                Field::Exif(ExifField::Shutter) => format!("{} s", decimal(number, language)),
                Field::Exif(ExifField::Width | ExifField::Height) => {
                    format!("{} px", language.number(number as u64))
                }
                _ => decimal(number, language),
            }
        }
    }
}

fn date(at: Timestamp) -> String {
    at.to_zoned_datetime(TimeZone::system())
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

/// At most one decimal, a trailing `.0` dropped.
fn decimal(number: f64, language: Language) -> String {
    let rounded = (number * 10.).round() / 10.;
    let text = if rounded.fract() == 0. {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    };
    match language {
        Language::En => text,
        Language::De => text.replace('.', ","),
    }
}

/// Decimal units as Finder shows them: `512 B`, `1.2 MB`.
pub fn size(bytes: u64, language: Language) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.;
    let mut unit = 0;
    while value >= 1000. && unit < UNITS.len() - 1 {
        value /= 1000.;
        unit += 1;
    }
    format!("{} {}", decimal(value, language), UNITS[unit])
}

/// The words for the first reason a row warns or blocks, conflicts first.
pub fn reason(conflicts: &[Conflict], warnings: &[Warning], language: Language) -> Option<String> {
    if let Some(conflict) = conflicts.first() {
        let key = match conflict {
            Conflict::InvalidName(error) => match error {
                NameError::Empty => Key::NameEmpty,
                NameError::Dots => Key::NameDots,
                NameError::Slash => Key::NameSlash,
                NameError::Nul => Key::NameNul,
                NameError::Colon => Key::NameColon,
                NameError::TooLong => Key::NameTooLong,
            },
            Conflict::Duplicate => Key::ConflictDuplicate,
            Conflict::Exists => Key::ConflictExists,
            Conflict::InvalidRules => Key::ConflictInvalidRules,
            Conflict::NotUnicode => Key::ConflictNotUnicode,
        };
        return Some(language.text(key).to_owned());
    }
    let warning = warnings.first()?;
    Some(match warning {
        Warning::MissingField(field) => language.fill(
            Key::WarningMissingField,
            &[("field", language.text(label(*field)))],
        ),
        Warning::Unreadable(_) => language.text(Key::WarningUnreadable).to_owned(),
        Warning::NoMatch => language.text(Key::WarningNoMatch).to_owned(),
        Warning::NoFolder => language.text(Key::WarningNoFolder).to_owned(),
        Warning::Hidden => language.text(Key::WarningHidden).to_owned(),
        Warning::LeadingWhitespace => language.text(Key::WarningLeadingSpace).to_owned(),
        Warning::TrailingWhitespace => language.text(Key::WarningTrailingSpace).to_owned(),
        Warning::TrailingDot => language.text(Key::WarningTrailingDot).to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_like_finder() {
        let en = Language::En;
        assert_eq!(size(512, en), "512 B");
        assert_eq!(size(1_234_567, en), "1.2 MB");
        assert_eq!(size(1_234_567, Language::De), "1,2 MB");
        let aperture = Field::Exif(ExifField::Aperture);
        assert_eq!(value(aperture, &Value::Number(2.8), en), "f/2.8");
        let shutter = Field::Exif(ExifField::Shutter);
        assert_eq!(value(shutter, &Value::Number(0.004), en), "1/250 s");
    }

    #[test]
    fn conflicts_win_over_warnings() {
        let words = reason(&[Conflict::Exists], &[Warning::Hidden], Language::En);
        assert_eq!(words.as_deref(), Some("Name taken in this folder"));
        let words = reason(
            &[],
            &[Warning::MissingField(Field::Exif(ExifField::Taken))],
            Language::En,
        );
        assert_eq!(words.as_deref(), Some("Date taken missing"));
    }
}

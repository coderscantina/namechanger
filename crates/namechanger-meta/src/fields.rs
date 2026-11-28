//! A set of fields as a bitmask, so the cache can tell cheaply which fields of a file it holds.

use namechanger_core::Field;
use namechanger_core::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FieldSet(u64);

impl FieldSet {
    pub(crate) const EXIF: Self = Self::range(0, 10);
    pub(crate) const AUDIO: Self = Self::range(10, 8);
    pub(crate) const PDF: Self = Self::range(18, 5);
    pub(crate) const FILE: Self = Self::range(23, 5).union(Self::range(33, 1));
    /// Both come from one type lookup.
    pub(crate) const KIND: Self = Self(1 << 24 | 1 << 33);

    const fn range(start: u32, len: u32) -> Self {
        Self(((1 << len) - 1) << start)
    }

    pub(crate) fn of(fields: &[Field]) -> Self {
        fields.iter().fold(Self::default(), |set, &field| {
            set.union(Self(1 << index(field)))
        })
    }

    pub(crate) fn contains(self, field: Field) -> bool {
        self.0 & (1 << index(field)) != 0
    }

    pub(crate) fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub(crate) fn covers(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }
}

fn index(field: Field) -> u32 {
    match field {
        Field::Exif(field) => match field {
            ExifField::Taken => 0,
            ExifField::CameraMake => 1,
            ExifField::CameraModel => 2,
            ExifField::LensModel => 3,
            ExifField::Iso => 4,
            ExifField::Aperture => 5,
            ExifField::Shutter => 6,
            ExifField::FocalLength => 7,
            ExifField::Width => 8,
            ExifField::Height => 9,
        },
        Field::Audio(field) => match field {
            AudioField::Title => 10,
            AudioField::Artist => 11,
            AudioField::AlbumArtist => 12,
            AudioField::Album => 13,
            AudioField::Track => 14,
            AudioField::Disc => 15,
            AudioField::Year => 16,
            AudioField::Genre => 17,
        },
        Field::Pdf(field) => match field {
            PdfField::Title => 18,
            PdfField::Author => 19,
            PdfField::Subject => 20,
            PdfField::Created => 21,
            PdfField::Pages => 22,
        },
        Field::File(field) => match field {
            FileField::Size => 23,
            FileField::Kind => 24,
            FileField::Created => 25,
            FileField::Modified => 26,
            FileField::Added => 27,
        },
        Field::Hash(algorithm) => match algorithm {
            HashAlgorithm::Md5 => 28,
            HashAlgorithm::Sha1 => 29,
            HashAlgorithm::Sha256 => 30,
            HashAlgorithm::Sha512 => 31,
            HashAlgorithm::Crc32 => 32,
        },
        Field::TypeId => 33,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_hold_their_fields_and_nothing_else() {
        assert!(FieldSet::EXIF.contains(Field::Exif(ExifField::Height)));
        assert!(!FieldSet::EXIF.contains(Field::Audio(AudioField::Title)));
        assert!(FieldSet::AUDIO.contains(Field::Audio(AudioField::Genre)));
        assert!(FieldSet::PDF.contains(Field::Pdf(PdfField::Pages)));
        assert!(!FieldSet::PDF.contains(Field::File(FileField::Size)));
    }
}

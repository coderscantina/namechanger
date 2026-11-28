//! Audio tags through lofty: ID3v2 (MP3, AIFF, WAV), Vorbis comments (FLAC, Ogg, Opus), MP4
//! `ilst` and APE. Audio properties and pictures are skipped, so only the tag blocks are read.

use std::fs::File;
use std::io::BufReader;

use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};
use namechanger_core::metadata::AudioField;
use namechanger_core::{Field, Metadata, Value};

/// A file lofty does not recognise has no audio fields.
pub(crate) fn read(file: File) -> Metadata {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tagged = Probe::new(BufReader::new(file))
        .options(options)
        .guess_file_type()
        .ok()
        .and_then(|probe| probe.read().ok());
    let Some(tagged) = tagged else {
        return Metadata::default();
    };
    tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .map(fields)
        .unwrap_or_default()
}

fn fields(tag: &Tag) -> Metadata {
    let text = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| Value::Text(value.to_owned()))
    };
    let number = |key| leading_number(tag.get_string(key)?).map(Value::Number);
    let year = tag
        .get_string(ItemKey::RecordingDate)
        .or_else(|| tag.get_string(ItemKey::Year))
        .and_then(leading_number);

    let values = [
        (AudioField::Title, text(tag.title().as_deref())),
        (AudioField::Artist, text(tag.artist().as_deref())),
        (
            AudioField::AlbumArtist,
            text(tag.get_string(ItemKey::AlbumArtist)),
        ),
        (AudioField::Album, text(tag.album().as_deref())),
        (AudioField::Track, number(ItemKey::TrackNumber)),
        (AudioField::Disc, number(ItemKey::DiscNumber)),
        (AudioField::Year, year.map(Value::Number)),
        (AudioField::Genre, text(tag.genre().as_deref())),
    ];
    values
        .into_iter()
        .filter_map(|(field, value)| Some((Field::Audio(field), value?)))
        .collect()
}

/// `7` from `07`, `7/12` and `1994` from `1994-05-01`.
fn leading_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse::<u32>().ok().map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::leading_number;

    #[test]
    fn numbers_come_from_the_leading_digits() {
        assert_eq!(leading_number("07"), Some(7.0));
        assert_eq!(leading_number(" 1/12"), Some(1.0));
        assert_eq!(leading_number("1994-05-01"), Some(1994.0));
        assert_eq!(leading_number("side A"), None);
    }
}

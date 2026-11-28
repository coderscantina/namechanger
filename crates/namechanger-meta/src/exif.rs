//! EXIF fields from image headers, and the creation date of MP4 and MOV movies.
//!
//! Only header bytes are read: JPEG segments up to the EXIF block or the start of the scan,
//! the first 512 KiB of TIFF-based files (TIFF, DNG, CR2, NEF, ARW), the `meta` box of HEIF,
//! and the `moov` box of a movie. Image data is never read.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

use exif::{In, Tag};
use jiff::Timestamp;
use namechanger_core::metadata::ExifField;
use namechanger_core::{Field, Metadata, Value};

use crate::time;

/// How much of a TIFF-based file to parse. IFD0 and the EXIF IFD sit at the start; pointers to
/// previews and maker notes further in are dropped as partial results.
const TIFF_PREFIX: u64 = 512 * 1024;

pub(crate) fn read(file: File) -> io::Result<Metadata> {
    let mut reader = BufReader::with_capacity(16 * 1024, file);
    let mut head = [0u8; 64];
    let len = {
        let buffered = reader.fill_buf()?;
        let len = buffered.len().min(head.len());
        head[..len].copy_from_slice(&buffered[..len]);
        len
    };
    let head = &head[..len];
    let raw = if head.starts_with(&[0xFF, 0xD8]) {
        jpeg_exif(&mut reader)?
    } else if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
        let mut prefix = Vec::new();
        reader.take(TIFF_PREFIX).read_to_end(&mut prefix)?;
        Some(prefix)
    } else if let Some(brands) = ftyp_brands(head) {
        if brands.as_chunks::<4>().0.iter().any(is_heif_brand) {
            return Ok(heif(&mut reader));
        }
        return movie_created(&mut reader).map(movie_metadata);
    } else if is_movie_atom(head) {
        return movie_created(&mut reader).map(movie_metadata);
    } else {
        None
    };
    Ok(raw.map(from_tiff).unwrap_or_default())
}

/// The TIFF bytes of the first `Exif` APP1 segment. Stops at the start of the scan, so a JPEG
/// without EXIF costs a few hundred bytes, not the whole image.
fn jpeg_exif(reader: &mut BufReader<File>) -> io::Result<Option<Vec<u8>>> {
    reader.seek_relative(2)?;
    loop {
        let mut marker = [0u8; 2];
        if reader.read_exact(&mut marker).is_err() || marker[0] != 0xFF {
            return Ok(None);
        }
        let code = marker[1];
        match code {
            // Fill bytes before a marker.
            0xFF => {
                reader.seek_relative(-1)?;
                continue;
            }
            0x01 | 0xD0..=0xD7 => continue,
            // Start of scan or end of image: no EXIF before the image data.
            0xDA | 0xD9 => return Ok(None),
            _ => {}
        }
        let mut length = [0u8; 2];
        reader.read_exact(&mut length)?;
        let Some(body) = usize::from(u16::from_be_bytes(length)).checked_sub(2) else {
            return Ok(None);
        };
        if code == 0xE1 && body > 6 {
            let mut segment = vec![0; body];
            reader.read_exact(&mut segment)?;
            if segment.starts_with(b"Exif\0\0") {
                segment.drain(..6);
                return Ok(Some(segment));
            }
        } else {
            reader.seek_relative(body as i64)?;
        }
    }
}

fn heif(reader: &mut BufReader<File>) -> Metadata {
    match exif::Reader::new().read_from_container(reader) {
        Ok(parsed) => fields(&parsed),
        Err(exif::Error::PartialResult(partial)) => fields(&partial.into_inner().0),
        Err(_) => Metadata::default(),
    }
}

fn from_tiff(raw: Vec<u8>) -> Metadata {
    match exif::Reader::new().continue_on_error(true).read_raw(raw) {
        Ok(parsed) => fields(&parsed),
        Err(exif::Error::PartialResult(partial)) => fields(&partial.into_inner().0),
        Err(_) => Metadata::default(),
    }
}

fn fields(parsed: &exif::Exif) -> Metadata {
    let get = |tag| parsed.get_field(tag, In::PRIMARY).map(|field| &field.value);
    let text = |tag| get(tag).and_then(ascii).map(Value::Text);
    let rational = |tag| match get(tag) {
        Some(exif::Value::Rational(values)) => values
            .first()
            .filter(|value| value.denom != 0)
            .map(|value| Value::Number(value.to_f64())),
        _ => None,
    };
    let uint = |tag| {
        get(tag)
            .and_then(|value| value.get_uint(0))
            .map(|value| Value::Number(value.into()))
    };
    let taken = taken(&get, Tag::DateTimeOriginal, Tag::OffsetTimeOriginal)
        .or_else(|| taken(&get, Tag::DateTimeDigitized, Tag::OffsetTimeDigitized));

    let values = [
        (ExifField::Taken, taken.map(Value::Timestamp)),
        (ExifField::CameraMake, text(Tag::Make)),
        (ExifField::CameraModel, text(Tag::Model)),
        (ExifField::LensModel, text(Tag::LensModel)),
        (ExifField::Iso, uint(Tag::PhotographicSensitivity)),
        (ExifField::Aperture, rational(Tag::FNumber)),
        (ExifField::Shutter, rational(Tag::ExposureTime)),
        (ExifField::FocalLength, rational(Tag::FocalLength)),
        (
            ExifField::Width,
            uint(Tag::PixelXDimension).or_else(|| uint(Tag::ImageWidth)),
        ),
        (
            ExifField::Height,
            uint(Tag::PixelYDimension).or_else(|| uint(Tag::ImageLength)),
        ),
    ];
    values
        .into_iter()
        .filter_map(|(field, value)| Some((Field::Exif(field), value?)))
        .collect()
}

fn taken<'a>(
    get: &impl Fn(Tag) -> Option<&'a exif::Value>,
    date: Tag,
    offset: Tag,
) -> Option<Timestamp> {
    let exif::Value::Ascii(parts) = get(date)? else {
        return None;
    };
    let mut parsed = exif::DateTime::from_ascii(parts.first()?).ok()?;
    if let Some(exif::Value::Ascii(parts)) = get(offset)
        && let Some(part) = parts.first()
    {
        // A malformed offset leaves the time local.
        let _ = parsed.parse_offset(part);
    }
    time::civil(
        i16::try_from(parsed.year).ok()?,
        parsed.month,
        parsed.day,
        parsed.hour,
        parsed.minute,
        parsed.second,
        parsed.offset.map(|minutes| i32::from(minutes) * 60),
    )
}

fn ascii(value: &exif::Value) -> Option<String> {
    let exif::Value::Ascii(parts) = value else {
        return None;
    };
    let text = String::from_utf8_lossy(parts.first()?);
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.to_owned())
}

/// The major and compatible brands of an ISO base media `ftyp` box at the start of `head`.
fn ftyp_brands(head: &[u8]) -> Option<&[u8]> {
    if head.get(4..8)? != b"ftyp" {
        return None;
    }
    let size = u32::from_be_bytes(head.get(..4)?.try_into().ok()?) as usize;
    let end = size.min(head.len());
    // Major brand, minor version, compatible brands.
    let brands = head.get(8..end)?;
    Some(brands)
}

fn is_heif_brand(brand: &[u8; 4]) -> bool {
    matches!(
        brand,
        b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"avif"
    )
}

/// Old QuickTime movies start without `ftyp`.
fn is_movie_atom(head: &[u8]) -> bool {
    matches!(
        head.get(4..8),
        Some(b"moov" | b"mdat" | b"wide" | b"free" | b"skip")
    )
}

fn movie_metadata(created: Option<Timestamp>) -> Metadata {
    created
        .map(|taken| (Field::Exif(ExifField::Taken), Value::Timestamp(taken)))
        .into_iter()
        .collect()
}

/// Seconds between 1904-01-01 and 1970-01-01, the epochs of QuickTime and Unix.
const QUICKTIME_EPOCH: i64 = 2_082_844_800;

/// Apple's creation date key in a movie's `keys` box: local time with its offset, the time the
/// camera recorded. Exports and edits keep it, while they often reset `mvhd`.
const APPLE_CREATION_DATE: &[u8] = b"com.apple.quicktime.creationdate";

/// Most bytes of an `mvhd`, `meta` or `udta` box read into memory; bigger ones are skipped.
const SMALL_BOX: u64 = 1024 * 1024;

/// The creation time of a movie: Apple's `com.apple.quicktime.creationdate` in `moov/meta` or
/// `moov/udta/meta` when present, else the `mvhd` time, in UTC as the format defines (zero
/// means unset). Skips other boxes, `mdat` and the track tables included, by seeking.
fn movie_created(reader: &mut BufReader<File>) -> io::Result<Option<Timestamp>> {
    reader.seek(SeekFrom::Start(0))?;
    let Some(moov) = find_box(reader, b"moov", u64::MAX)? else {
        return Ok(None);
    };
    let mut utc = None;
    let mut apple = None;
    let mut walked = 0u64;
    while walked < moov {
        let Some((kind, payload, size)) = next_box(reader)? else {
            break;
        };
        let wanted = matches!(&kind, b"mvhd" | b"meta" | b"udta");
        if wanted && payload <= SMALL_BOX {
            let mut body = vec![0; payload as usize];
            reader.read_exact(&mut body)?;
            match &kind {
                b"mvhd" => utc = mvhd_created(&body),
                b"meta" => apple = apple.or_else(|| apple_created(&body)),
                _ => {
                    apple = apple.or_else(|| {
                        boxes(&body)
                            .filter(|(kind, _)| kind == b"meta")
                            .find_map(|(_, meta)| apple_created(meta))
                    })
                }
            }
        } else if size == u64::MAX {
            break;
        } else {
            reader.seek_relative(i64::try_from(payload).map_err(io::Error::other)?)?;
        }
        walked = walked.saturating_add(size);
    }
    Ok(apple.or(utc))
}

fn mvhd_created(body: &[u8]) -> Option<Timestamp> {
    let seconds = if *body.first()? == 1 {
        u64::from_be_bytes(body.get(4..12)?.try_into().ok()?)
    } else {
        u64::from(u32::from_be_bytes(body.get(4..8)?.try_into().ok()?))
    };
    if seconds == 0 {
        return None;
    }
    let unix = i64::try_from(seconds).ok()? - QUICKTIME_EPOCH;
    Timestamp::from_second(unix).ok()
}

/// Apple's creation date from the payload of a `meta` box: the `keys` box names it, the
/// `ilst` item with that 1-based index holds it as UTF-8 text.
fn apple_created(meta: &[u8]) -> Option<Timestamp> {
    // QuickTime's `meta` has no version and flags, the ISO one (and ffmpeg's) does.
    let meta = match meta.get(..4) {
        Some([0, 0, 0, 0]) => &meta[4..],
        _ => meta,
    };
    let (_, keys) = boxes(meta).find(|(kind, _)| kind == b"keys")?;
    let count = u32::from_be_bytes(keys.get(4..8)?.try_into().ok()?);
    let mut entries = keys.get(8..)?;
    let mut index = None;
    for number in 1..=count {
        let size = u32::from_be_bytes(entries.get(..4)?.try_into().ok()?) as usize;
        let entry = entries.get(4..size)?;
        if entry.starts_with(b"mdta") && &entry[4..] == APPLE_CREATION_DATE {
            index = Some(number);
            break;
        }
        entries = &entries[size..];
    }
    let index = index?.to_be_bytes();
    let (_, ilst) = boxes(meta).find(|(kind, _)| kind == b"ilst")?;
    let (_, item) = boxes(ilst).find(|(kind, _)| *kind == index)?;
    let (_, data) = boxes(item).find(|(kind, _)| kind == b"data")?;
    // Type and locale, then the value.
    let text = std::str::from_utf8(data.get(8..)?).ok()?;
    apple_date(text.trim_end_matches('\0').trim())
}

/// `2024-09-01T14:03:00+0200`, as iPhones write it, or with `+02:00` or `Z`.
fn apple_date(text: &str) -> Option<Timestamp> {
    text.parse()
        .ok()
        .or_else(|| Timestamp::strptime("%Y-%m-%dT%H:%M:%S%z", text).ok())
}

/// Sibling boxes in memory, as (kind, payload). Stops at a box that does not fit.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let kind: [u8; 4] = data.get(4..8)?.try_into().ok()?;
        let payload = data.get(8..size)?;
        data = &data[size..];
        Some((kind, payload))
    })
}

/// Reads the next box header: its kind, payload size and whole size (`u64::MAX` for a box that
/// runs to the end of the file). `None` at the end or at a broken header.
fn next_box(reader: &mut BufReader<File>) -> io::Result<Option<([u8; 4], u64, u64)>> {
    let mut header = [0u8; 8];
    if reader.read_exact(&mut header).is_err() {
        return Ok(None);
    }
    let mut size = u64::from(u32::from_be_bytes([
        header[0], header[1], header[2], header[3],
    ]));
    let mut header_len = 8;
    if size == 1 {
        let mut large = [0u8; 8];
        reader.read_exact(&mut large)?;
        size = u64::from_be_bytes(large);
        header_len = 16;
    } else if size == 0 {
        size = u64::MAX;
    }
    let kind = [header[4], header[5], header[6], header[7]];
    Ok(size
        .checked_sub(header_len)
        .map(|payload| (kind, payload, size)))
}

/// Walks sibling boxes within `limit` bytes from the current position and stops inside the
/// first box of `kind`, returning the size of its payload.
fn find_box(reader: &mut BufReader<File>, kind: &[u8; 4], limit: u64) -> io::Result<Option<u64>> {
    let mut walked = 0u64;
    while walked < limit {
        let Some((found, payload, size)) = next_box(reader)? else {
            return Ok(None);
        };
        if &found == kind {
            return Ok(Some(payload));
        }
        if size == u64::MAX {
            return Ok(None);
        }
        reader.seek_relative(i64::try_from(payload).map_err(io::Error::other)?)?;
        walked = walked.saturating_add(size);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_dates_take_either_offset_form() {
        let want: Timestamp = "2024-09-01T14:03:00Z".parse().expect("timestamp");
        assert_eq!(apple_date("2024-09-01T16:03:00+0200"), Some(want));
        assert_eq!(apple_date("2024-09-01T16:03:00+02:00"), Some(want));
        assert_eq!(apple_date("2024-09-01T14:03:00Z"), Some(want));
        assert_eq!(apple_date("2024-09-01 16:03"), None);
    }

    /// QuickTime's own `meta` layout, as iPhones write it: no version and flags.
    #[test]
    fn apple_meta_without_version_flags() {
        let boxed = |kind: &[u8], body: &[u8]| {
            let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out
        };
        let mut keys = vec![0, 0, 0, 0, 0, 0, 0, 2];
        keys.extend(boxed(b"mdta", b"com.apple.quicktime.make"));
        keys.extend(boxed(b"mdta", APPLE_CREATION_DATE));
        let value = [&[0, 0, 0, 1, 0, 0, 0, 0][..], b"2024-09-01T16:03:00+0200"].concat();
        let ilst = [
            boxed(
                &1u32.to_be_bytes(),
                &boxed(b"data", b"\0\0\0\x01\0\0\0\0Apple"),
            ),
            boxed(&2u32.to_be_bytes(), &boxed(b"data", &value)),
        ]
        .concat();
        let meta = [boxed(b"keys", &keys), boxed(b"ilst", &ilst)].concat();
        assert_eq!(apple_created(&meta), "2024-09-01T14:03:00Z".parse().ok());
    }
}

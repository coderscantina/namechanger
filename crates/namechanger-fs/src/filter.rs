//! Filters narrow the batch. Conditions compose with AND; the items they drop are reported as
//! excluded, because they still belong in core's `Folder` entries.

use std::collections::HashMap;

use jiff::Timestamp;
use namechanger_core::metadata::{ExifField, FileField};
use namechanger_core::{Field, Item, ItemKind, Metadata, MetadataSource, Value};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

/// The kinds the kind filter offers, mapped from the UTI on macOS and the MIME type on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Image,
    Audio,
    Video,
    /// Text, PDF, office documents, spreadsheets and presentations.
    Document,
    Folder,
    /// Everything else, packages and links included.
    Other,
}

/// One filter condition. An item is kept when it meets every condition in the list.
#[derive(Clone, Debug)]
pub enum Condition {
    /// The item is any of these kinds.
    Kind(Vec<Kind>),
    /// The file name contains this text, ignoring case and Unicode normalization.
    NameContains(String),
    /// The size in bytes is within `min..=max`. Folders, packages and links count as zero.
    Size { min: Option<u64>, max: Option<u64> },
    /// The pattern matches somewhere in the file name.
    Regex(Regex),
    /// The EXIF date taken is within `from..until`. Items without one are excluded.
    Taken {
        from: Option<Timestamp>,
        until: Option<Timestamp>,
    },
}

/// Indices into the filtered slice, ascending, so `kept` keeps the list order the Serializer
/// numbers by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filtered {
    pub kept: Vec<usize>,
    pub excluded: Vec<usize>,
}

/// The metadata fields `conditions` read. Load them for the batch with `Meta::load` first, so
/// [`filter`] is served from the cache.
pub fn filter_fields(conditions: &[Condition]) -> Vec<Field> {
    let mut fields = Vec::new();
    for condition in conditions {
        let field = match condition {
            Condition::Kind(_) => Field::File(FileField::Kind),
            Condition::Taken { .. } => Field::Exif(ExifField::Taken),
            _ => continue,
        };
        if !fields.contains(&field) {
            fields.push(field);
        }
    }
    fields
}

/// Splits `items` into kept and excluded by `conditions`. No conditions keep everything. An item
/// whose metadata cannot be read counts as kind other without a date taken.
pub fn filter(items: &[Item], conditions: &[Condition], source: &dyn MetadataSource) -> Filtered {
    let fields = filter_fields(conditions);
    let needles: Vec<Option<String>> = conditions
        .iter()
        .map(|condition| match condition {
            Condition::NameContains(text) => Some(fold_case(text)),
            _ => None,
        })
        .collect();
    let mut kinds = HashMap::new();
    let mut filtered = Filtered::default();
    for (index, item) in items.iter().enumerate() {
        let metadata = if fields.is_empty() {
            None
        } else {
            source.fetch(item, &fields).ok()
        };
        let name = item
            .path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        let keep = conditions
            .iter()
            .zip(&needles)
            .all(|(condition, needle)| match condition {
                Condition::Kind(wanted) => {
                    wanted.contains(&classify(item, metadata.as_ref(), &mut kinds))
                }
                Condition::NameContains(_) => needle
                    .as_deref()
                    .is_some_and(|needle| fold_case(&name).contains(needle)),
                Condition::Size { min, max } => {
                    min.is_none_or(|min| item.size >= min) && max.is_none_or(|max| item.size <= max)
                }
                Condition::Regex(pattern) => pattern.is_match(&name),
                Condition::Taken { from, until } => {
                    match metadata
                        .as_ref()
                        .and_then(|m| m.get(Field::Exif(ExifField::Taken)))
                    {
                        Some(Value::Timestamp(taken)) => {
                            from.is_none_or(|from| *taken >= from)
                                && until.is_none_or(|until| *taken < until)
                        }
                        _ => false,
                    }
                }
            });
        if keep {
            filtered.kept.push(index);
        } else {
            filtered.excluded.push(index);
        }
    }
    filtered
}

/// The kind of one item, reading its file kind through `source`.
pub fn kind_of(item: &Item, source: &dyn MetadataSource) -> Kind {
    let metadata = source.fetch(item, &[Field::File(FileField::Kind)]).ok();
    classify(item, metadata.as_ref(), &mut HashMap::new())
}

/// Folders and links by their item kind, files and packages by their type identifier. `cache`
/// holds identifiers already mapped; a batch has few distinct ones.
fn classify(item: &Item, metadata: Option<&Metadata>, cache: &mut HashMap<String, Kind>) -> Kind {
    match item.kind {
        ItemKind::Folder => return Kind::Folder,
        ItemKind::Symlink => return Kind::Other,
        ItemKind::File | ItemKind::Package => {}
    }
    let Some(Value::Text(identifier)) = metadata.and_then(|m| m.get(Field::File(FileField::Kind)))
    else {
        return Kind::Other;
    };
    if let Some(&kind) = cache.get(identifier) {
        return kind;
    }
    let kind = platform::kind(identifier);
    cache.insert(identifier.clone(), kind);
    kind
}

fn fold_case(text: &str) -> String {
    text.nfc().flat_map(char::to_lowercase).collect()
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::NSString;
    use objc2_uniform_type_identifiers::{
        UTType, UTTypeAudio, UTTypeCompositeContent, UTTypeImage, UTTypeMovie, UTTypePresentation,
        UTTypeSpreadsheet, UTTypeText, UTTypeVideo,
    };

    use super::Kind;

    /// By conformance, so `com.canon.cr3-raw-image` is an image and `public.mpeg-4` a video.
    pub(super) fn kind(identifier: &str) -> Kind {
        autoreleasepool(|_| {
            let Some(content_type) = UTType::typeWithIdentifier(&NSString::from_str(identifier))
            else {
                return Kind::Other;
            };
            let conforms = |other: &UTType| content_type.conformsToType(other);
            // SAFETY: immutable statics UniformTypeIdentifiers exports.
            unsafe {
                if conforms(UTTypeImage) {
                    Kind::Image
                } else if conforms(UTTypeAudio) {
                    Kind::Audio
                } else if conforms(UTTypeMovie) || conforms(UTTypeVideo) {
                    Kind::Video
                } else if conforms(UTTypeText)
                    || conforms(UTTypeCompositeContent)
                    || conforms(UTTypeSpreadsheet)
                    || conforms(UTTypePresentation)
                {
                    Kind::Document
                } else {
                    Kind::Other
                }
            }
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::Kind;

    const DOCUMENTS: [&str; 6] = [
        "application/pdf",
        "application/rtf",
        "application/msword",
        "application/vnd.ms-excel",
        "application/vnd.ms-powerpoint",
        "application/epub+zip",
    ];

    pub(super) fn kind(mime: &str) -> Kind {
        let (top, _) = mime.split_once('/').unwrap_or((mime, ""));
        match top {
            "image" => Kind::Image,
            "audio" => Kind::Audio,
            "video" => Kind::Video,
            "text" => Kind::Document,
            _ if DOCUMENTS.contains(&mime)
                || mime.starts_with("application/vnd.openxmlformats-officedocument.")
                || mime.starts_with("application/vnd.oasis.opendocument.") =>
            {
                Kind::Document
            }
            _ => Kind::Other,
        }
    }
}

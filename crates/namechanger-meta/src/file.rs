//! File fields: size and modified from the item, created from the birth time (`statx` on
//! Linux), the type identifier (a UTI on macOS, a MIME type on Linux) and `kind_name` of it as
//! the readable kind, and added on macOS only.

use std::fs;
use std::io;

use jiff::Timestamp;
use namechanger_core::metadata::FileField;
use namechanger_core::{Field, Item, Metadata, Value};

use crate::fields::FieldSet;
use crate::kind::kind_name;

pub(crate) fn read(item: &Item, wanted: FieldSet) -> io::Result<Metadata> {
    let want = |field| wanted.contains(Field::File(field));
    let want_kind = want(FileField::Kind) || wanted.contains(Field::TypeId);
    let mut metadata = Metadata::default();
    if want(FileField::Size) {
        metadata.insert(
            Field::File(FileField::Size),
            Value::Number(item.size as f64),
        );
    }
    if want(FileField::Modified) {
        metadata.insert(
            Field::File(FileField::Modified),
            Value::Timestamp(item.modified),
        );
    }
    if want(FileField::Created) {
        // `created` is an error where the file system keeps no birth time.
        let created = fs::symlink_metadata(&item.path)?
            .created()
            .ok()
            .and_then(|time| Timestamp::try_from(time).ok());
        if let Some(created) = created {
            metadata.insert(Field::File(FileField::Created), Value::Timestamp(created));
        }
    }
    if want_kind || want(FileField::Added) {
        let facts = platform::facts(item, want_kind)?;
        if let Some(identifier) = facts.kind.filter(|_| want_kind) {
            metadata.insert(
                Field::File(FileField::Kind),
                Value::Text(kind_name(&identifier)),
            );
            metadata.insert(Field::TypeId, Value::Text(identifier));
        }
        if let Some(added) = facts.added.filter(|_| want(FileField::Added)) {
            metadata.insert(Field::File(FileField::Added), Value::Timestamp(added));
        }
    }
    Ok(metadata)
}

#[derive(Default)]
struct Facts {
    kind: Option<String>,
    added: Option<Timestamp>,
}

#[cfg(target_os = "macos")]
mod platform {
    use std::io;

    use jiff::Timestamp;
    use namechanger_core::Item;
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{
        NSDate, NSString, NSURL, NSURLAddedToDirectoryDateKey, NSURLContentTypeKey,
        NSURLResourceKey,
    };
    use objc2_uniform_type_identifiers::UTType;

    use super::Facts;

    /// One NSURL lookup gives the content type Finder shows (`public.jpeg`, `public.folder`,
    /// `com.apple.application-bundle`) and the date the item was added to its folder.
    pub(super) fn facts(item: &Item, _kind: bool) -> io::Result<Facts> {
        let path = item
            .path
            .to_str()
            .ok_or_else(|| io::Error::other("path is not UTF-8"))?;
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let value = |key: &NSURLResourceKey| {
                let mut value = None;
                // SAFETY: `value` is a valid out pointer for the duration of the call.
                unsafe { url.getResourceValue_forKey_error(&mut value, key) }
                    .ok()
                    .and(value)
            };
            // SAFETY: the keys are immutable statics Foundation exports.
            let (content_type, added) = unsafe {
                (
                    value(NSURLContentTypeKey),
                    value(NSURLAddedToDirectoryDateKey),
                )
            };
            Ok(Facts {
                kind: content_type
                    .and_then(|value| value.downcast::<UTType>().ok())
                    .map(|uti| uti.identifier().to_string()),
                added: added
                    .and_then(|value| value.downcast::<NSDate>().ok())
                    .and_then(|date| {
                        let seconds = date.timeIntervalSince1970();
                        Timestamp::from_duration(jiff::SignedDuration::from_secs_f64(seconds)).ok()
                    }),
            })
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::fs::File;
    use std::io::{self, Read};

    use namechanger_core::{Item, ItemKind};

    use super::Facts;

    /// The MIME type from the first bytes, then from the extension. Linux has no date added.
    pub(super) fn facts(item: &Item, kind: bool) -> io::Result<Facts> {
        if !kind {
            return Ok(Facts::default());
        }
        let kind = match item.kind {
            ItemKind::Folder | ItemKind::Package => "inode/directory".to_owned(),
            ItemKind::Symlink => "inode/symlink".to_owned(),
            ItemKind::File => {
                let mut head = Vec::with_capacity(8192);
                File::open(&item.path)?.take(8192).read_to_end(&mut head)?;
                mime(&item.path, &head)
            }
        };
        Ok(Facts {
            kind: Some(kind),
            added: None,
        })
    }

    fn mime(path: &std::path::Path, head: &[u8]) -> String {
        if head.is_empty() {
            return "application/x-empty".to_owned();
        }
        if let Some(found) = infer::get(head) {
            return found.mime_type().to_owned();
        }
        if let Some(guess) = mime_guess::from_path(path).first_raw() {
            return guess.to_owned();
        }
        // A cut multibyte character at the end of the window still counts as text.
        let utf8 = match std::str::from_utf8(head) {
            Ok(_) => true,
            Err(error) => error.error_len().is_none(),
        };
        let text = utf8 && !head.contains(&0);
        if text {
            "text/plain"
        } else {
            "application/octet-stream"
        }
        .to_owned()
    }
}

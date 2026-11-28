//! Readable file kinds. `Field::TypeId` holds the type identifier (a UTI on macOS, a MIME
//! type on Linux) because the kind filter maps from it; [`kind_name`] turns that identifier
//! into the name `FileField::Kind` returns.

/// The readable kind for a type identifier, as `FileField::Kind` returns it: "PDF document" or
/// "PDF-Dokument" from the system's own, localized names on macOS, a short English description
/// on Linux.
pub fn kind_name(identifier: &str) -> String {
    platform::name(identifier)
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_foundation::NSString;
    use objc2_uniform_type_identifiers::UTType;

    /// Dynamic types (unknown extensions) have no description. Finder calls those "Document".
    pub(super) fn name(identifier: &str) -> String {
        UTType::typeWithIdentifier(&NSString::from_str(identifier))
            .and_then(|uti| uti.localizedDescription())
            .map_or_else(|| "Document".to_owned(), |name| name.to_string())
    }
}

#[cfg(target_os = "macos")]
#[cfg(test)]
mod tests {
    use super::kind_name;

    /// Finder's names follow the system language, so only the language-free parts are exact.
    #[test]
    fn system_names_for_common_types() {
        assert!(kind_name("com.adobe.pdf").contains("PDF"));
        assert!(kind_name("public.jpeg").contains("JPEG"));
        assert!(!kind_name("public.folder").is_empty());
        assert_eq!(kind_name("dyn.age80g55r"), "Document");
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub(super) fn name(mime: &str) -> String {
        let essence = mime.split(';').next().unwrap_or(mime).trim();
        if let Some((_, description)) = TABLE.iter().find(|(known, _)| *known == essence) {
            return (*description).to_owned();
        }
        match essence.split_once('/') {
            Some((_, subtype)) if !subtype.is_empty() => subtype,
            _ => essence,
        }
        .to_owned()
    }

    const TABLE: &[(&str, &str)] = &[
        ("inode/directory", "Folder"),
        ("inode/symlink", "Link"),
        ("application/x-empty", "Empty file"),
        ("application/octet-stream", "Binary data"),
        ("application/pdf", "PDF document"),
        ("application/zip", "ZIP archive"),
        ("application/gzip", "Gzip archive"),
        ("application/x-tar", "TAR archive"),
        ("application/x-7z-compressed", "7-Zip archive"),
        ("application/json", "JSON document"),
        ("application/xml", "XML document"),
        ("application/rtf", "Rich text document"),
        ("application/msword", "Word document"),
        (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "Word document",
        ),
        ("application/vnd.ms-excel", "Excel spreadsheet"),
        (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "Excel spreadsheet",
        ),
        ("application/vnd.ms-powerpoint", "PowerPoint presentation"),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "PowerPoint presentation",
        ),
        ("image/jpeg", "JPEG image"),
        ("image/png", "PNG image"),
        ("image/gif", "GIF image"),
        ("image/webp", "WebP image"),
        ("image/heic", "HEIC image"),
        ("image/tiff", "TIFF image"),
        ("image/svg+xml", "SVG image"),
        ("audio/mpeg", "MP3 audio"),
        ("audio/flac", "FLAC audio"),
        ("audio/ogg", "Ogg audio"),
        ("audio/mp4", "MPEG-4 audio"),
        ("audio/x-wav", "WAV audio"),
        ("video/mp4", "MPEG-4 video"),
        ("video/quicktime", "QuickTime movie"),
        ("video/x-matroska", "Matroska video"),
        ("video/webm", "WebM video"),
        ("text/plain", "Plain text document"),
        ("text/html", "HTML document"),
        ("text/csv", "CSV document"),
        ("text/markdown", "Markdown document"),
    ];

    #[cfg(test)]
    mod tests {
        use super::name;

        #[test]
        fn known_unknown_and_generic_types() {
            assert_eq!(name("application/pdf"), "PDF document");
            assert_eq!(name("image/jpeg"), "JPEG image");
            assert_eq!(name("inode/directory"), "Folder");
            assert_eq!(name("image/x-canon-cr2"), "x-canon-cr2");
            assert_eq!(name("application/x-foo"), "x-foo");
        }
    }
}

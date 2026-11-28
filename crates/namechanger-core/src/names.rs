//! Splitting names into stem and extension, and the per-platform name rules.

use crate::item::{ItemKind, Platform};
use crate::row::{NameError, Warning};

/// The double extensions known by default, lowercase.
pub const DEFAULT_DOUBLE_EXTENSIONS: [&str; 4] = ["tar.gz", "tar.bz2", "tar.xz", "tar.zst"];

/// How names split into stem and extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extensions {
    /// Double extensions kept whole, lowercase, without the leading dot (`tar.gz`).
    pub double: Vec<String>,
    /// "Treat folder suffix as extension". Packages always split their suffix.
    pub folder_suffix: bool,
}

impl Default for Extensions {
    fn default() -> Self {
        Self {
            double: DEFAULT_DOUBLE_EXTENSIONS.map(str::to_owned).to_vec(),
            folder_suffix: false,
        }
    }
}

impl Extensions {
    /// Splits a name into stem and extension, the extension without its dot.
    ///
    /// The extension is the text after the last dot, or a known double extension. A name that
    /// starts with its only dot (`.zshrc`) or ends in a dot (`trailing dot.`) has none.
    /// Folders have one only with `folder_suffix`; packages always do, so `Photos.photoslibrary`
    /// keeps its suffix.
    pub fn split<'a>(&self, name: &'a str, kind: ItemKind) -> (&'a str, &'a str) {
        if kind == ItemKind::Folder && !self.folder_suffix {
            return (name, "");
        }
        let bytes = name.as_bytes();
        for double in &self.double {
            let len = double.len() + 1;
            if bytes.len() > len
                && bytes[bytes.len() - len] == b'.'
                && bytes[bytes.len() - double.len()..].eq_ignore_ascii_case(double.as_bytes())
            {
                let dot = bytes.len() - len;
                return (&name[..dot], &name[dot + 1..]);
            }
        }
        match name.rfind('.') {
            Some(dot) if dot > 0 && dot + 1 < name.len() => (&name[..dot], &name[dot + 1..]),
            _ => (name, ""),
        }
    }
}

/// Checks a new name against the platform's rules. Warnings are pushed to `warnings`, the first
/// blocking problem is returned.
pub fn validate_name(
    name: &str,
    platform: Platform,
    warnings: &mut Vec<Warning>,
) -> Result<(), NameError> {
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name == "." || name == ".." {
        return Err(NameError::Dots);
    }
    if name.contains('/') {
        return Err(NameError::Slash);
    }
    if name.contains('\0') {
        return Err(NameError::Nul);
    }
    if platform == Platform::Macos && name.contains(':') {
        return Err(NameError::Colon);
    }
    if name.len() > 255 {
        return Err(NameError::TooLong);
    }
    if name.starts_with('.') {
        warnings.push(Warning::Hidden);
    }
    if name.starts_with(char::is_whitespace) {
        warnings.push(Warning::LeadingWhitespace);
    }
    if name.ends_with(char::is_whitespace) {
        warnings.push(Warning::TrailingWhitespace);
    }
    if name.ends_with('.') {
        warnings.push(Warning::TrailingDot);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_the_contract() {
        let ext = Extensions::default();
        let table = [
            ("IMG_4821.JPG", ItemKind::File, ("IMG_4821", "JPG")),
            ("archive.tar.gz", ItemKind::File, ("archive", "tar.gz")),
            ("BACKUP.TAR.BZ2", ItemKind::File, ("BACKUP", "TAR.BZ2")),
            ("report.final.txt", ItemKind::File, ("report.final", "txt")),
            (".zshrc", ItemKind::File, (".zshrc", "")),
            (".hidden.txt", ItemKind::File, (".hidden", "txt")),
            (".tar.gz", ItemKind::File, (".tar", "gz")),
            ("no_extension", ItemKind::File, ("no_extension", "")),
            ("trailing dot.", ItemKind::File, ("trailing dot.", "")),
            (
                "plain folder.app.backup",
                ItemKind::Folder,
                ("plain folder.app.backup", ""),
            ),
            (
                "Photos.photoslibrary",
                ItemKind::Package,
                ("Photos", "photoslibrary"),
            ),
            ("link.txt", ItemKind::Symlink, ("link", "txt")),
            (
                "Caf\u{e9}.t\u{e9}xt",
                ItemKind::File,
                ("Caf\u{e9}", "t\u{e9}xt"),
            ),
        ];
        for (name, kind, expected) in table {
            assert_eq!(ext.split(name, kind), expected, "{name}");
        }
        let folders = Extensions {
            folder_suffix: true,
            ..Extensions::default()
        };
        assert_eq!(
            folders.split("Holiday.album", ItemKind::Folder),
            ("Holiday", "album")
        );
    }

    #[test]
    fn name_rules_per_platform() {
        let check = |name: &str, platform| {
            let mut warnings = Vec::new();
            (validate_name(name, platform, &mut warnings), warnings)
        };
        use Platform::{Linux, Macos};
        assert_eq!(check("", Macos).0, Err(NameError::Empty));
        assert_eq!(check("..", Linux).0, Err(NameError::Dots));
        assert_eq!(check("a/b", Linux).0, Err(NameError::Slash));
        assert_eq!(check("a\0b", Linux).0, Err(NameError::Nul));
        assert_eq!(check("a:b", Macos).0, Err(NameError::Colon));
        assert_eq!(check("a:b", Linux), (Ok(()), vec![]));
        assert_eq!(
            check(&"\u{e9}".repeat(128), Linux).0,
            Err(NameError::TooLong)
        );
        assert_eq!(check(&"e".repeat(255), Linux).0, Ok(()));
        assert_eq!(check(".env", Macos), (Ok(()), vec![Warning::Hidden]));
        assert_eq!(
            check(" a. ", Linux).1,
            vec![Warning::LeadingWhitespace, Warning::TrailingWhitespace]
        );
        assert_eq!(check("a.", Linux).1, vec![Warning::TrailingDot]);
    }
}

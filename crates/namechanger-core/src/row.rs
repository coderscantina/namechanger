//! The preview result for one row: its new name, what changed, and why it warns or blocks.
//! Reasons are typed, the front ends word and localize them.

use std::ops::Range;

use crate::metadata::{Field, MetadataError};
use crate::text;

/// One row of the preview, in the order of the items it was composed from.
#[derive(Clone, Debug, PartialEq)]
pub struct RowResult {
    pub(crate) name: String,
    /// Byte length of the stem in `name`; the rest is `.` and the extension, if any.
    pub(crate) stem_len: usize,
    pub(crate) renamed: bool,
    pub(crate) changed_old: Range<usize>,
    pub(crate) changed_new: Range<usize>,
    pub(crate) warnings: Vec<Warning>,
    pub(crate) conflicts: Vec<Conflict>,
}

/// The status a row shows. A conflict blocks Apply, a warning never does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Unchanged,
    Renamed,
    Warning,
    Conflict,
}

/// Why a row warns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// A metadata or hash field the file lacks; the part used its fallback.
    MissingField(Field),
    /// Metadata could not be read at all; every metadata part used its fallback.
    Unreadable(MetadataError),
    /// Smart Extract found nothing; the part used its fallback.
    NoMatch,
    /// Path Component has no folder at that level, or no path below the import root.
    NoFolder,
    /// The new name starts with `.`, so the file becomes hidden.
    Hidden,
    LeadingWhitespace,
    TrailingWhitespace,
    TrailingDot,
}

/// Why a row blocks Apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// The new name fails the platform's name rules.
    InvalidName(NameError),
    /// Another row in the batch gets the same name in the same folder.
    Duplicate,
    /// An entry with that name stays in the folder: not in the batch, or not renamed away.
    Exists,
    /// The rule list is invalid, see [`crate::Composer::errors`].
    InvalidRules,
    /// The original name is not valid UTF-8, so no rule can rebuild it.
    NotUnicode,
}

/// Name rules from the rename plan contract that block a rename.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameError {
    Empty,
    /// `.` or `..`.
    Dots,
    /// Contains `/`.
    Slash,
    /// Contains NUL.
    Nul,
    /// Contains `:`, which Finder shows as `/` (macOS).
    Colon,
    /// Longer than 255 bytes in UTF-8.
    TooLong,
}

impl RowResult {
    pub(crate) fn new(name: String, stem_len: usize, original: &str) -> Self {
        let mut row = Self {
            name,
            stem_len,
            renamed: false,
            changed_old: 0..0,
            changed_new: 0..0,
            warnings: Vec::new(),
            conflicts: Vec::new(),
        };
        row.compare(original);
        row
    }

    /// Recomputes `renamed` and the changed ranges after `name` changed.
    pub(crate) fn compare(&mut self, original: &str) {
        self.renamed = self.name != original;
        (self.changed_old, self.changed_new) = changed(original, &self.name);
    }

    /// The full new name, extension included.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The new name without `.` and extension.
    pub fn stem(&self) -> &str {
        &self.name[..self.stem_len]
    }

    /// True when the new name differs from the original in any byte, case and Unicode form
    /// included.
    pub fn is_renamed(&self) -> bool {
        self.renamed
    }

    /// Byte range in the original name that differs, on grapheme boundaries. Empty when
    /// unchanged.
    pub fn changed_old(&self) -> Range<usize> {
        self.changed_old.clone()
    }

    /// Byte range in the new name that differs, on grapheme boundaries, for highlighting.
    pub fn changed_new(&self) -> Range<usize> {
        self.changed_new.clone()
    }

    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    pub fn status(&self) -> Status {
        if !self.conflicts.is_empty() {
            Status::Conflict
        } else if !self.warnings.is_empty() {
            Status::Warning
        } else if self.renamed {
            Status::Renamed
        } else {
            Status::Unchanged
        }
    }
}

/// The differing middle of two names: everything between their common prefix and common
/// suffix, widened to grapheme boundaries.
fn changed(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    if old == new {
        return (0..0, 0..0);
    }
    let mut prefix = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((at, _), _)| at);
    let ascii = old.is_ascii() && new.is_ascii();
    if !ascii {
        prefix = text::floor_boundary(old, prefix).min(text::floor_boundary(new, prefix));
    }
    let room = old.len().min(new.len()) - prefix;
    let mut suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>()
        .min(room);
    if !ascii {
        let old_end = text::ceil_boundary(old, old.len() - suffix);
        let new_end = text::ceil_boundary(new, new.len() - suffix);
        suffix = (old.len() - old_end).min(new.len() - new_end);
    }
    (prefix..old.len() - suffix, prefix..new.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::changed;

    #[test]
    fn changed_ranges() {
        assert_eq!(changed("abc.txt", "abc.txt"), (0..0, 0..0));
        assert_eq!(
            changed(
                "Holiday Report 09.01.2024.pdf",
                "Holiday Report 2024-09-01.pdf"
            ),
            (15..25, 15..25)
        );
        assert_eq!(changed("a.txt", "A.txt"), (0..1, 0..1));
        assert_eq!(changed("aa", "aaa"), (2..2, 2..3));
        // A combining accent removed: the whole cluster counts as changed.
        assert_eq!(changed("Cafe\u{301}.txt", "Cafe.txt"), (3..6, 3..4));
        assert_eq!(changed("x \u{1F389}", "x \u{1F38A}"), (2..6, 2..6));
    }
}

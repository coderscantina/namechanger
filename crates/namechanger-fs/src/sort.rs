//! List order. The Serializer numbers rows in the order of the slice it gets, so sorting the
//! list (or moving rows by hand) is how the user decides the numbers.

use std::cmp::Ordering;

use jiff::Timestamp;
use namechanger_core::{Item, ItemKind};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortBy {
    /// Natural order by folder, then by name: `file2` before `file10`, ignoring case and accents.
    #[default]
    Name,
    /// Modification time.
    Modified,
    Size,
    /// Folders, packages, files and links, then by extension.
    Kind,
    /// The order the user dragged rows into. [`sort`] leaves it as it is.
    Manual,
}

/// Sorts the list, ties broken by natural name order and then the path, so the same items
/// always come out in the same order. `descending` reverses the result.
pub fn sort(items: &mut Vec<Item>, by: SortBy, descending: bool) {
    if by == SortBy::Manual {
        return;
    }
    let mut keyed: Vec<(Key, Item)> = items.drain(..).map(|item| (key(&item, by), item)).collect();
    keyed.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| x.path.cmp(&y.path)));
    if descending {
        keyed.reverse();
    }
    items.extend(keyed.into_iter().map(|(_, item)| item));
}

/// Moves the items at `rows` (indices in `items`, in any order) together in front of the item
/// now at `before`, keeping their relative order. A `before` past the end moves them to the end,
/// one inside the moved rows puts them where the first unmoved item after it was.
pub fn move_items(items: &mut Vec<Item>, rows: &[usize], before: usize) {
    let mut picked = vec![false; items.len()];
    for &row in rows {
        if let Some(slot) = picked.get_mut(row) {
            *slot = true;
        }
    }
    let at = picked[..before.min(items.len())]
        .iter()
        .filter(|&&moved| !moved)
        .count();
    let mut moved = Vec::with_capacity(rows.len());
    let mut rest = Vec::with_capacity(items.len());
    for (item, &is_moved) in items.drain(..).zip(&picked) {
        if is_moved {
            moved.push(item);
        } else {
            rest.push(item);
        }
    }
    rest.splice(at..at, moved);
    *items = rest;
}

/// Natural order: digit runs compare by value (`file2` before `file10`), letters ignore case and
/// accents, and only exact ties fall back to code point order.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    natural(&fold(a), &fold(b)).then_with(|| a.cmp(b))
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum First {
    None,
    Time(Timestamp),
    Size(u64),
    Kind(u8, Folded),
}

#[derive(PartialEq, Eq)]
struct Folded(String);

impl Ord for Folded {
    fn cmp(&self, other: &Self) -> Ordering {
        natural(&self.0, &other.0)
    }
}

impl PartialOrd for Folded {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    first: First,
    folder: Folded,
    name: Folded,
}

fn key(item: &Item, by: SortBy) -> Key {
    let folded = |text: Option<&std::ffi::OsStr>| {
        Folded(fold(&text.map(|t| t.to_string_lossy()).unwrap_or_default()))
    };
    let first = match by {
        SortBy::Name | SortBy::Manual => First::None,
        SortBy::Modified => First::Time(item.modified),
        SortBy::Size => First::Size(item.size),
        SortBy::Kind => {
            let rank = match item.kind {
                ItemKind::Folder => 0,
                ItemKind::Package => 1,
                ItemKind::File => 2,
                ItemKind::Symlink => 3,
            };
            First::Kind(rank, folded(item.path.extension()))
        }
    };
    Key {
        first,
        folder: folded(item.path.parent().map(|p| p.as_os_str())),
        name: folded(item.path.file_name()),
    }
}

/// Lowercase without accents: decomposed, combining marks dropped.
fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfd()
        .filter(|&c| !is_combining_mark(c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Compares bytes, digit runs by value. UTF-8 byte order is code point order. Equal numbers with
/// fewer leading zeros come first, decided only when the rest is equal.
fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    let mut zeros = Ordering::Equal;
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let end_a = digits_end(a, i);
            let end_b = digits_end(b, j);
            let (x, y) = (trim_zeros(&a[i..end_a]), trim_zeros(&b[j..end_b]));
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if order != Ordering::Equal {
                return order;
            }
            if zeros == Ordering::Equal {
                zeros = (end_a - i).cmp(&(end_b - j));
            }
            (i, j) = (end_a, end_b);
        } else {
            match a[i].cmp(&b[j]) {
                Ordering::Equal => (i, j) = (i + 1, j + 1),
                order => return order,
            }
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then(zeros)
}

fn digits_end(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|b| !b.is_ascii_digit())
        .map_or(bytes.len(), |n| start + n)
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let start = digits
        .iter()
        .position(|&b| b != b'0')
        .unwrap_or(digits.len());
    &digits[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|&n| n.to_owned()).collect();
        names.sort_by(|a, b| natural_cmp(a, b));
        names
    }

    #[test]
    fn numbers_compare_by_value() {
        assert_eq!(
            sorted(&["file10.txt", "file2.txt", "file1.txt", "file02.txt"]),
            ["file1.txt", "file2.txt", "file02.txt", "file10.txt"]
        );
    }

    #[test]
    fn case_and_accents_are_ignored() {
        assert_eq!(
            sorted(&["zebra", "Éclair", "apple", "Banana", "eclair"]),
            ["apple", "Banana", "eclair", "Éclair", "zebra"]
        );
        assert_eq!(
            natural_cmp("Café", "cafe\u{301}"),
            "Café".cmp("cafe\u{301}")
        );
        assert_eq!(
            natural(&fold("Café"), &fold("cafe\u{301}")),
            Ordering::Equal
        );
    }
}

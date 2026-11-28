//! Conflicts against supplied folder facts, Make unique, and the ordered rename plan.

use std::borrow::{Borrow, Cow};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::item::{Item, Platform, VolumeFacts};
use crate::names::validate_name;
use crate::row::{Conflict, RowResult};

/// What core knows about one folder: how its volume compares names and which entries it holds.
/// `namechanger-fs` builds one per folder at import; it is reused for every keystroke.
#[derive(Clone, Debug)]
pub struct Folder {
    facts: VolumeFacts,
    /// Comparison keys of every entry, batch items included.
    entries: HashSet<Box<str>>,
}

impl Folder {
    /// `names` are the folder's entries as listed. Including the batch items is fine.
    pub fn new<I>(facts: VolumeFacts, names: I) -> Self
    where
        I: IntoIterator,
        I::Item: AsRef<OsStr>,
    {
        let entries = names
            .into_iter()
            .map(|name| key(&name.as_ref().to_string_lossy(), facts).into())
            .collect();
        Self { facts, entries }
    }

    pub fn facts(&self) -> VolumeFacts {
        self.facts
    }

    fn contains(&self, key: &str) -> bool {
        self.entries.contains(key)
    }
}

/// Folders by path, the parent paths of the batch items.
pub type Folders = HashMap<PathBuf, Folder>;

/// Facts assumed for a folder missing from [`Folders`]: the strictest comparison, no entries.
const UNKNOWN: VolumeFacts = VolumeFacts {
    case_sensitive: false,
    normalization_insensitive: true,
};

/// How a volume compares a name: NFC when it is normalization-insensitive, lowercased when it
/// is case-insensitive, exact bytes otherwise.
pub fn key(name: &str, facts: VolumeFacts) -> Cow<'_, str> {
    if name.is_ascii() {
        return if facts.case_sensitive || !name.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Borrowed(name)
        } else {
            Cow::Owned(name.to_ascii_lowercase())
        };
    }
    let normal: Cow<'_, str> =
        if facts.normalization_insensitive && is_nfc_quick(name.chars()) != IsNormalized::Yes {
            Cow::Owned(name.nfc().collect())
        } else {
            Cow::Borrowed(name)
        };
    if facts.case_sensitive {
        normal
    } else {
        Cow::Owned(normal.to_lowercase())
    }
}

/// Whether two names differ only in case or Unicode form, which always hops through a temp
/// name.
fn loosely_equal(a: &str, b: &str) -> bool {
    key(a, UNKNOWN) == key(b, UNKNOWN)
}

fn file_name(item: &Item) -> Cow<'_, str> {
    item.path
        .file_name()
        .map_or(Cow::Borrowed(""), |name| name.to_string_lossy())
}

fn parent(item: &Item) -> &Path {
    item.path.parent().unwrap_or(Path::new(""))
}

/// Marks rows that clash with each other or with entries that stay in their folder, after
/// running Make unique when `make_unique` is set. `items` and `rows` are the same batch in the
/// same order, as [`crate::Composer::compose`] returns it.
pub fn check_conflicts<T: Borrow<Item>>(
    items: &[T],
    rows: &mut [RowResult],
    folders: &Folders,
    make_unique: bool,
    platform: Platform,
) {
    let mut groups: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (index, item) in items.iter().enumerate().take(rows.len()) {
        groups.entry(parent(item.borrow())).or_default().push(index);
    }
    for (folder_path, members) in groups {
        let folder = folders.get(folder_path);
        let facts = folder.map_or(UNKNOWN, Folder::facts);
        let mut freed: HashSet<String> = HashSet::new();
        let mut kept: HashSet<String> = HashSet::new();
        for &index in &members {
            let old = file_name(items[index].borrow());
            let old = key(&old, facts).into_owned();
            if rows[index].renamed {
                freed.insert(old);
            } else {
                kept.insert(old);
            }
        }
        let taken = |key: &str| {
            kept.contains(key) || (folder.is_some_and(|f| f.contains(key)) && !freed.contains(key))
        };
        let renamed: Vec<usize> = members.into_iter().filter(|&i| rows[i].renamed).collect();
        if make_unique {
            uniquify(items, rows, &renamed, facts, &taken, platform);
        }
        let mut targets: HashMap<String, Vec<usize>> = HashMap::new();
        for &index in &renamed {
            let target = key(&rows[index].name, facts).into_owned();
            if taken(&target) {
                rows[index].conflicts.push(Conflict::Exists);
            }
            targets.entry(target).or_default().push(index);
        }
        for clash in targets.values().filter(|rows| rows.len() > 1) {
            for &index in clash {
                rows[index].conflicts.push(Conflict::Duplicate);
            }
        }
    }
}

/// Appends ` 2`, ` 3`, ... before the extension of every renamed row whose name is taken by an
/// entry that stays or by an earlier row, using the lowest counter no row or entry holds.
fn uniquify<T: Borrow<Item>>(
    items: &[T],
    rows: &mut [RowResult],
    renamed: &[usize],
    facts: VolumeFacts,
    taken: &dyn Fn(&str) -> bool,
    platform: Platform,
) {
    let mut reserved: HashSet<String> = HashSet::new();
    let mut clashing = Vec::new();
    for &index in renamed {
        let target = key(&rows[index].name, facts).into_owned();
        if taken(&target) || reserved.contains(&target) {
            clashing.push(index);
        } else {
            reserved.insert(target);
        }
    }
    for index in clashing {
        let row = &mut rows[index];
        let (stem, rest) = row.name.split_at(row.stem_len);
        let (stem, rest) = (stem.to_owned(), rest.to_owned());
        for counter in 2u64.. {
            let candidate = format!("{stem} {counter}{rest}");
            let candidate_key = key(&candidate, facts).into_owned();
            if !taken(&candidate_key) && !reserved.contains(&candidate_key) {
                reserved.insert(candidate_key);
                row.stem_len = candidate.len() - rest.len();
                row.name = candidate;
                break;
            }
        }
        row.compare(&file_name(items[index].borrow()));
        row.warnings.retain(|w| !is_name_warning(w));
        row.conflicts
            .retain(|c| !matches!(c, Conflict::InvalidName(_)));
        if let Err(error) = validate_name(&row.name, platform, &mut row.warnings) {
            row.conflicts.push(Conflict::InvalidName(error));
        }
    }
}

fn is_name_warning(warning: &crate::row::Warning) -> bool {
    use crate::row::Warning;
    matches!(
        warning,
        Warning::Hidden
            | Warning::LeadingWhitespace
            | Warning::TrailingWhitespace
            | Warning::TrailingDot
    )
}

/// One `rename(from, to)` within one folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep {
    /// Index of the item in the batch; its identity is checked before the step runs.
    pub item: usize,
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    /// Rows still in conflict. Rows that were never checked against each other with
    /// [`check_conflicts`] but share a target count too.
    #[error("{0} rows are in conflict")]
    Conflicts(usize),
}

/// Orders the renames of a conflict-free batch.
///
/// Folders run deepest first, so no step refers to a renamed parent. Within a folder a step
/// waits for the step that frees its target. Each cycle is broken by moving its first member
/// in display order to `.namechanger-<journal_id>-<n>`, and case-only or normalization-only
/// renames always hop through such a temp name. `n` counts from 1 across the plan.
pub fn build_plan<T: Borrow<Item>>(
    items: &[T],
    rows: &[RowResult],
    folders: &Folders,
    journal_id: &str,
) -> Result<Vec<PlanStep>, PlanError> {
    let conflicts = rows.iter().filter(|row| !row.conflicts.is_empty()).count();
    if conflicts > 0 {
        return Err(PlanError::Conflicts(conflicts));
    }
    let mut groups: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (index, (item, row)) in items.iter().zip(rows).enumerate() {
        if row.renamed {
            groups.entry(parent(item.borrow())).or_default().push(index);
        }
    }
    let mut groups: Vec<(&Path, Vec<usize>)> = groups.into_iter().collect();
    groups.sort_by(|(a, _), (b, _)| {
        b.components()
            .count()
            .cmp(&a.components().count())
            .then(a.cmp(b))
    });

    let mut planner = Planner {
        steps: Vec::new(),
        journal_id,
        temps: 0,
    };
    for (folder_path, members) in groups {
        let facts = folders.get(folder_path).map_or(UNKNOWN, Folder::facts);
        let names: Vec<(Cow<'_, str>, &str)> = members
            .iter()
            .map(|&i| (file_name(items[i].borrow()), rows[i].name.as_str()))
            .collect();
        let mut targets = HashSet::new();
        for (_, new) in &names {
            if !targets.insert(key(new, facts)) {
                return Err(PlanError::Conflicts(2));
            }
        }
        let by_source: HashMap<String, usize> = names
            .iter()
            .enumerate()
            .map(|(slot, (old, _))| (key(old, facts).into_owned(), slot))
            .collect();
        // The step whose source is this step's target, so it must run first.
        let blocker: Vec<Option<usize>> = names
            .iter()
            .enumerate()
            .map(|(slot, (_, new))| {
                by_source
                    .get(key(new, facts).as_ref())
                    .copied()
                    .filter(|&other| other != slot)
            })
            .collect();
        let mut done = vec![false; members.len()];
        for start in 0..members.len() {
            if done[start] {
                continue;
            }
            let mut chain = vec![start];
            let mut cycle = false;
            let mut current = start;
            while let Some(next) = blocker[current] {
                if done[next] {
                    break;
                }
                if next == start {
                    cycle = true;
                    break;
                }
                chain.push(next);
                current = next;
            }
            let step = |slot: usize| {
                let (old, new) = &names[slot];
                (
                    members[slot],
                    folder_path.join(old.as_ref()),
                    folder_path.join(new),
                )
            };
            if cycle {
                let (item, from, to) = step(start);
                let temp = planner.temp(folder_path);
                planner.push(item, from, temp.clone());
                for &slot in chain[1..].iter().rev() {
                    let (item, from, to) = step(slot);
                    planner.direct(item, from, to);
                }
                planner.push(item, temp, to);
            } else {
                for &slot in chain.iter().rev() {
                    let (item, from, to) = step(slot);
                    planner.direct(item, from, to);
                }
            }
            for slot in chain {
                done[slot] = true;
            }
        }
    }
    Ok(planner.steps)
}

struct Planner<'a> {
    steps: Vec<PlanStep>,
    journal_id: &'a str,
    temps: u64,
}

impl Planner<'_> {
    fn temp(&mut self, folder: &Path) -> PathBuf {
        self.temps += 1;
        folder.join(format!(".namechanger-{}-{}", self.journal_id, self.temps))
    }

    fn push(&mut self, item: usize, from: PathBuf, to: PathBuf) {
        self.steps.push(PlanStep { item, from, to });
    }

    /// One step, or two through a temp name when only case or Unicode form changes.
    fn direct(&mut self, item: usize, from: PathBuf, to: PathBuf) {
        let same = match (from.file_name(), to.file_name()) {
            (Some(a), Some(b)) => loosely_equal(&a.to_string_lossy(), &b.to_string_lossy()),
            _ => false,
        };
        if same {
            let folder = from.parent().unwrap_or(Path::new("")).to_path_buf();
            let temp = self.temp(&folder);
            self.push(item, from, temp.clone());
            self.push(item, temp, to);
        } else {
            self.push(item, from, to);
        }
    }
}

//! The files in a window: every imported item in list order, the rows the filters show, and
//! the folder facts core checks new names against. No gpui, so it is tested directly.
//!
//! Filters compose with AND. Conditions on the name and size run here at once; conditions that
//! read metadata (kind, date taken) are evaluated in the background by the window, which hands
//! the paths that pass to [`Batch::set_passed`]. Until then, items not yet evaluated are hidden.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::SharedString;
use namechanger_core::{FileId, Folders, Item, NoMetadata, RowResult};
use namechanger_fs::{Condition, SortBy};

#[derive(Default)]
pub struct Batch {
    /// Every item, in list order.
    items: Vec<Item>,
    /// Paths in the list, so a second import of the same path adds nothing.
    seen: HashSet<PathBuf>,
    /// The paths the user imported, in order, so a change of import options can import them
    /// again.
    roots: Vec<PathBuf>,
    folders: Arc<Folders>,
    sort: SortBy,
    descending: bool,
    /// The name filter field.
    filter: String,
    /// Conditions that need no metadata, besides the name filter.
    quick: Vec<Condition>,
    /// Conditions that read metadata, evaluated by the window.
    slow: Vec<Condition>,
    /// Paths that meet every slow condition, as of the last evaluation.
    passed: Option<HashSet<PathBuf>>,
    /// The items the filters show, in list order: what is composed and renamed.
    shown: Arc<[Item]>,
    /// The file name of every shown item.
    names: Arc<[SharedString]>,
    /// Index in `items` of every shown item.
    shown_at: Vec<usize>,
}

/// Where items moved on disk: old path to new path. Values already hold the moves of their
/// parents, so a renamed file in a renamed folder maps to its full new path.
pub type Moves = HashMap<PathBuf, PathBuf>;

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn shown(&self) -> &Arc<[Item]> {
        &self.shown
    }

    pub fn names(&self) -> &Arc<[SharedString]> {
        &self.names
    }

    pub fn folders(&self) -> &Arc<Folders> {
        &self.folders
    }

    pub fn seen(&self) -> &HashSet<PathBuf> {
        &self.seen
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn sort(&self) -> (SortBy, bool) {
        (self.sort, self.descending)
    }

    /// Remembers paths the user imported, for [`Batch::clear`] and a new import.
    pub fn add_roots(&mut self, paths: &[PathBuf]) {
        for path in paths {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
            if !self.roots.contains(&path) {
                self.roots.push(path);
            }
        }
    }

    /// Drops every item but keeps the roots, the sort and the filters, before importing the
    /// roots again with other options.
    pub fn clear(&mut self) {
        self.items.clear();
        self.seen.clear();
        self.folders = Arc::default();
        self.passed = self.passed.take().map(|_| HashSet::new());
        self.refresh();
    }

    /// Adds the items whose paths are not in the list yet, reads the folders they are in, and
    /// sorts the list. Returns how many were added.
    pub fn add(&mut self, items: Vec<Item>) -> usize {
        let before = self.items.len();
        let folders = Arc::make_mut(&mut self.folders);
        for item in items {
            if !self.seen.insert(item.path.clone()) {
                continue;
            }
            if let Some(parent) = item.path.parent()
                && !folders.contains_key(parent)
            {
                // A folder that can't be listed is compared with the strictest rules and no
                // known entries, which core does for a missing entry.
                if let Ok(folder) = namechanger_fs::folder(parent) {
                    folders.insert(parent.to_owned(), folder);
                }
            }
            self.items.push(item);
        }
        let added = self.items.len() - before;
        if added > 0 {
            namechanger_fs::sort(&mut self.items, self.sort, self.descending);
            self.refresh();
        }
        added
    }

    pub fn set_sort(&mut self, sort: SortBy, descending: bool) {
        self.sort = sort;
        self.descending = descending;
        namechanger_fs::sort(&mut self.items, sort, descending);
        self.refresh();
    }

    /// Shows only items whose name contains `text`, ignoring case and Unicode form.
    pub fn set_filter(&mut self, text: &str) {
        if self.filter != text {
            text.clone_into(&mut self.filter);
            self.refresh();
        }
    }

    /// Replaces the conditions besides the name filter. Conditions that read metadata keep
    /// their last verdict while they stay the same, so editing a size does not hide every row
    /// until the kinds are read again.
    pub fn set_conditions(&mut self, conditions: Vec<Condition>) {
        let (slow, quick): (Vec<_>, Vec<_>) = conditions.into_iter().partition(|condition| {
            !namechanger_fs::filter_fields(std::slice::from_ref(condition)).is_empty()
        });
        // Kind and date conditions hold no regex, so their debug form compares them.
        if format!("{slow:?}") != format!("{:?}", self.slow) {
            self.passed = (!slow.is_empty()).then(HashSet::new);
            self.slow = slow;
        }
        self.quick = quick;
        self.refresh();
    }

    /// The conditions that read metadata, when there are any: evaluate them over
    /// [`Batch::items`] and hand the result to [`Batch::set_passed`].
    pub fn slow_conditions(&self) -> Option<&[Condition]> {
        (!self.slow.is_empty()).then_some(self.slow.as_slice())
    }

    /// The paths that meet the slow conditions.
    pub fn set_passed(&mut self, passed: HashSet<PathBuf>) {
        if !self.slow.is_empty() {
            self.passed = Some(passed);
            self.refresh();
        }
    }

    /// The moves of the shown rows that were renamed by `rows`, deepest last, so a file inside
    /// a renamed folder gets its folder's new name too.
    pub fn moves_of(&self, rows: &[RowResult]) -> Moves {
        let mut renamed: Vec<(&Path, &str)> = rows
            .iter()
            .zip(self.shown.iter())
            .filter(|(row, _)| row.is_renamed())
            .map(|(row, item)| (item.path.as_path(), row.name()))
            .collect();
        renamed.sort_by_key(|(path, _)| path.components().count());
        let mut moves = Moves::new();
        for (path, name) in renamed {
            let Some(parent) = path.parent() else {
                continue;
            };
            let new = rewrite(parent, &moves).join(name);
            moves.insert(path.to_owned(), new);
        }
        moves
    }

    /// Moves items to where they are now, and reads the folders they left and entered again.
    /// Rows keep their places, so nothing jumps.
    pub fn apply_moves(&mut self, moves: &Moves) {
        if moves.is_empty() {
            return;
        }
        let mut touched = HashSet::new();
        for item in &mut self.items {
            let new = rewrite(&item.path, moves);
            if new == item.path {
                continue;
            }
            self.seen.remove(&item.path);
            if let Some(passed) = self.passed.as_mut()
                && passed.remove(&item.path)
            {
                passed.insert(new.clone());
            }
            touched.extend(item.path.parent().map(Path::to_path_buf));
            touched.extend(new.parent().map(Path::to_path_buf));
            self.seen.insert(new.clone());
            item.path = new;
            let root = rewrite(&item.root, moves);
            if root != *item.root {
                item.root = Arc::from(root.as_path());
            }
        }
        for root in &mut self.roots {
            *root = rewrite(root, moves);
        }
        let folders = Arc::make_mut(&mut self.folders);
        for parent in touched {
            match namechanger_fs::folder(&parent) {
                Ok(folder) => folders.insert(parent, folder),
                Err(_) => folders.remove(&parent),
            };
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        let mut conditions = self.quick.clone();
        if !self.filter.is_empty() {
            conditions.push(Condition::NameContains(self.filter.clone()));
        }
        let passed = self.passed.as_ref().filter(|_| !self.slow.is_empty());
        self.shown_at = if conditions.is_empty() && passed.is_none() {
            (0..self.items.len()).collect()
        } else {
            namechanger_fs::filter(&self.items, &conditions, &NoMetadata)
                .kept
                .into_iter()
                .filter(|&at| passed.is_none_or(|passed| passed.contains(&self.items[at].path)))
                .collect()
        };
        self.shown = self
            .shown_at
            .iter()
            .map(|&at| self.items[at].clone())
            .collect();
        self.names = self
            .shown
            .iter()
            .map(|item| {
                item.path
                    .file_name()
                    .map_or_else(SharedString::default, |name| {
                        SharedString::from(name.to_string_lossy().into_owned())
                    })
            })
            .collect();
    }
}

/// `path` with the deepest moved ancestor (or itself) replaced by where it moved.
fn rewrite(path: &Path, moves: &Moves) -> PathBuf {
    if moves.is_empty() {
        return path.to_owned();
    }
    for ancestor in path.ancestors() {
        if let Some(new) = moves.get(ancestor) {
            return match path.strip_prefix(ancestor) {
                Ok(rest) if rest.as_os_str().is_empty() => new.clone(),
                Ok(rest) => new.join(rest),
                Err(_) => new.clone(),
            };
        }
    }
    path.to_owned()
}

/// Finds where items went after renames outside the batch's knowledge (undo, redo, recovery):
/// each item whose path no longer holds its file identity is looked up by identity in its
/// folder. Shallow items first, so files inside a renamed folder are found under its new name.
/// Items that are gone stay where they were.
pub fn find_moves(items: &[Item]) -> Moves {
    let mut order: Vec<&Item> = items.iter().collect();
    order.sort_by_key(|item| item.path.components().count());
    let mut moves = Moves::new();
    let mut listings: HashMap<PathBuf, HashMap<FileId, OsString>> = HashMap::new();
    for item in order {
        let current = rewrite(&item.path, &moves);
        let here = std::fs::symlink_metadata(&current)
            .is_ok_and(|meta| meta.dev() == item.id.dev && meta.ino() == item.id.ino);
        if here {
            continue;
        }
        let Some(parent) = current.parent() else {
            continue;
        };
        let listing = listings
            .entry(parent.to_owned())
            .or_insert_with(|| list_ids(parent));
        if let Some(name) = listing.get(&item.id) {
            moves.insert(item.path.clone(), parent.join(name));
        }
    }
    moves
}

/// The identity of every entry in a folder. An unreadable folder has none.
fn list_ids(folder: &Path) -> HashMap<FileId, OsString> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return HashMap::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            Some((
                FileId {
                    dev: meta.dev(),
                    ino: meta.ino(),
                },
                entry.file_name(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_fs::ImportOptions;
    use namechanger_meta::CancelToken;

    fn import(paths: &[&Path], options: ImportOptions, batch: &mut Batch) {
        let mut seen = batch.seen().clone();
        let mut found = Vec::new();
        namechanger_fs::import(paths, options, &mut seen, &CancelToken::new(), |items| {
            found.extend(items)
        })
        .expect("not cancelled");
        batch.add(found);
    }

    fn names(batch: &Batch) -> Vec<&str> {
        batch.names().iter().map(|name| name.as_ref()).collect()
    }

    #[test]
    fn imports_sort_filter_and_skip_duplicates() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["file10.txt", "file2.txt", "Photo.jpg"] {
            std::fs::write(dir.path().join(name), name).expect("write");
        }
        let mut batch = Batch::default();
        import(&[dir.path()], ImportOptions::default(), &mut batch);
        import(&[dir.path()], ImportOptions::default(), &mut batch);
        assert_eq!(names(&batch), ["file2.txt", "file10.txt", "Photo.jpg"]);
        assert!(batch.folders().contains_key(dir.path()));

        batch.set_filter("FILE");
        assert_eq!(names(&batch), ["file2.txt", "file10.txt"]);
        batch.set_sort(SortBy::Name, true);
        assert_eq!(names(&batch), ["file10.txt", "file2.txt"]);
    }

    #[test]
    fn conditions_compose_with_and() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a1.txt"), "x").expect("write");
        std::fs::write(dir.path().join("a2.txt"), "xxxxxxxxxx").expect("write");
        std::fs::write(dir.path().join("b3.txt"), "xxxxxxxxxx").expect("write");
        let mut batch = Batch::default();
        import(&[dir.path()], ImportOptions::default(), &mut batch);
        batch.set_conditions(vec![Condition::Size {
            min: Some(5),
            max: None,
        }]);
        assert_eq!(names(&batch), ["a2.txt", "b3.txt"]);
        batch.set_filter("a");
        assert_eq!(names(&batch), ["a2.txt"]);
        batch.set_filter("");
        batch.set_conditions(vec![Condition::Regex(
            regex::Regex::new(r"^\w\d").expect("regex"),
        )]);
        assert_eq!(names(&batch), ["a1.txt", "a2.txt", "b3.txt"]);
    }

    #[test]
    fn slow_conditions_show_what_passed() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["a.txt", "b.txt"] {
            std::fs::write(dir.path().join(name), name).expect("write");
        }
        let mut batch = Batch::default();
        import(&[dir.path()], ImportOptions::default(), &mut batch);
        batch.set_conditions(vec![Condition::Kind(vec![namechanger_fs::Kind::Document])]);
        assert!(batch.slow_conditions().is_some());
        assert!(names(&batch).is_empty(), "hidden until evaluated");
        batch.set_passed(HashSet::from([dir.path().join("b.txt")]));
        assert_eq!(names(&batch), ["b.txt"]);
        batch.set_conditions(Vec::new());
        assert_eq!(names(&batch), ["a.txt", "b.txt"]);
    }

    #[test]
    fn renamed_folders_carry_their_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().join("A");
        std::fs::create_dir(&folder).expect("mkdir");
        std::fs::write(folder.join("x.txt"), "x").expect("write");
        let options = ImportOptions {
            subfolders: true,
            include_folders: true,
            ..ImportOptions::default()
        };
        let mut batch = Batch::default();
        batch.add_roots(&[dir.path().to_owned()]);
        import(&[dir.path()], options, &mut batch);
        assert_eq!(names(&batch), ["A", "x.txt"]);

        // Rename the file, then its folder, as an apply does (deepest first).
        std::fs::rename(folder.join("x.txt"), folder.join("y.txt")).expect("rename");
        std::fs::rename(&folder, dir.path().join("B")).expect("rename");
        let moves = find_moves(batch.items());
        batch.apply_moves(&moves);
        let paths: Vec<_> = batch.shown().iter().map(|item| item.path.clone()).collect();
        assert_eq!(
            paths,
            [dir.path().join("B"), dir.path().join("B").join("y.txt")]
        );
        assert!(batch.seen().contains(&dir.path().join("B").join("y.txt")));
    }

    #[test]
    fn moves_of_rows_follow_parents() {
        let mut moves = Moves::new();
        moves.insert(PathBuf::from("/t/A"), PathBuf::from("/t/B"));
        assert_eq!(
            rewrite(Path::new("/t/A/x.txt"), &moves),
            PathBuf::from("/t/B/x.txt")
        );
        assert_eq!(rewrite(Path::new("/t/A"), &moves), PathBuf::from("/t/B"));
        assert_eq!(rewrite(Path::new("/t/AB"), &moves), PathBuf::from("/t/AB"));
    }

    #[test]
    fn clear_keeps_roots() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.txt"), "a").expect("write");
        let mut batch = Batch::default();
        batch.add_roots(&[dir.path().to_owned(), dir.path().to_owned()]);
        import(&[dir.path()], ImportOptions::default(), &mut batch);
        batch.clear();
        assert!(batch.is_empty());
        assert_eq!(batch.roots(), [dir.path().to_owned()]);
    }
}

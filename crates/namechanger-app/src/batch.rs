//! The files in a window: every imported item in list order, the rows the filter shows, and
//! the folder facts core checks new names against. No gpui, so it is tested directly.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::SharedString;
use namechanger_core::{Folders, Item, NoMetadata, RowResult};
use namechanger_fs::{Condition, SortBy};

#[derive(Default)]
pub struct Batch {
    /// Every item, in list order.
    items: Vec<Item>,
    /// Paths in the list, so a second import of the same path adds nothing.
    seen: HashSet<PathBuf>,
    folders: Arc<Folders>,
    sort: SortBy,
    descending: bool,
    filter: String,
    /// The items the filter shows, in list order: what is composed and renamed.
    shown: Arc<[Item]>,
    /// The file name of every shown item.
    names: Arc<[SharedString]>,
    /// Index in `items` of every shown item.
    shown_at: Vec<usize>,
}

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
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

    pub fn sort(&self) -> (SortBy, bool) {
        (self.sort, self.descending)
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

    /// Takes the new names of the shown rows that were renamed: each item gets its new path
    /// and the folders their new entries. Rows keep their places, so nothing jumps.
    pub fn renamed(&mut self, rows: &[RowResult]) {
        let mut touched = HashSet::new();
        for (row, &at) in rows.iter().zip(&self.shown_at) {
            if !row.is_renamed() {
                continue;
            }
            let item = &mut self.items[at];
            let Some(parent) = item.path.parent().map(Path::to_path_buf) else {
                continue;
            };
            self.seen.remove(&item.path);
            item.path = parent.join(row.name());
            self.seen.insert(item.path.clone());
            touched.insert(parent);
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
        self.shown_at = if self.filter.is_empty() {
            (0..self.items.len()).collect()
        } else {
            let condition = [Condition::NameContains(self.filter.clone())];
            namechanger_fs::filter(&self.items, &condition, &NoMetadata).kept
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

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_fs::ImportOptions;
    use namechanger_meta::CancelToken;

    fn import(paths: &[&Path], batch: &mut Batch) {
        let mut seen = batch.seen().clone();
        let mut found = Vec::new();
        namechanger_fs::import(
            paths,
            ImportOptions::default(),
            &mut seen,
            &CancelToken::new(),
            |items| found.extend(items),
        )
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
        import(&[dir.path()], &mut batch);
        import(&[dir.path()], &mut batch);
        assert_eq!(names(&batch), ["file2.txt", "file10.txt", "Photo.jpg"]);
        assert!(batch.folders().contains_key(dir.path()));

        batch.set_filter("FILE");
        assert_eq!(names(&batch), ["file2.txt", "file10.txt"]);
        batch.set_sort(SortBy::Name, true);
        assert_eq!(names(&batch), ["file10.txt", "file2.txt"]);
    }
}

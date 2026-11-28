//! The history of journal entries, undo and redo, and pruning.

use std::collections::HashMap;

use jiff::Timestamp;

use crate::journal::{
    ApplyOptions, Error, Footer, Journal, KEEP, Outcome, in_use, items_that_ran, read_summary,
};

/// One journal entry as the history shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub created: Timestamp,
    pub kind: EntryKind,
    /// Items the entry renames.
    pub items: u64,
    pub state: EntryState,
    /// [`Journal::undo`] can reverse it: an apply or redo not undone since.
    pub undoable: bool,
    /// [`Journal::redo`] can reverse it: an undo with no new apply after it.
    pub redoable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Apply,
    Undo { of: String },
    Redo { of: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryState {
    Complete,
    /// An apply that stopped before `step`.
    Stopped {
        step: u64,
        error: String,
    },
    /// No footer: the process died. `done` of the entry's items had a rename run, worked out
    /// from where the files are now, as [`Journal::recover`] does.
    Interrupted {
        done: u64,
    },
}

impl Journal {
    /// Every entry, newest first. Entries another process is still writing are left out.
    pub fn history(&self) -> Result<Vec<Entry>, Error> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut kinds: HashMap<String, usize> = HashMap::new();
        for id in self.ids()? {
            let path = self.path(&id);
            let Some((header, footer)) = read_summary(&path)? else {
                // Created but no header yet: no rename ran. Drop it once its writer is gone.
                if !in_use(&path)? {
                    std::fs::remove_file(&path).map_err(crate::journal::io_error(&path))?;
                }
                continue;
            };
            let state = match footer {
                Some(Footer::Complete) => EntryState::Complete,
                Some(Footer::Stopped { step, error }) => EntryState::Stopped { step, error },
                None if in_use(&path)? => continue,
                None => EntryState::Interrupted {
                    done: items_that_ran(&path)?,
                },
            };
            let kind = match header.undoes {
                None => EntryKind::Apply,
                Some(of) => match kinds.get(&of).map(|&i| &entries[i].kind) {
                    Some(EntryKind::Undo { .. }) => EntryKind::Redo { of },
                    _ => EntryKind::Undo { of },
                },
            };
            kinds.insert(id.clone(), entries.len());
            entries.push(Entry {
                id,
                created: header.created,
                kind,
                items: header.items,
                state,
                undoable: false,
                redoable: false,
            });
        }
        // Replay the stacks: an apply clears redo, an undo moves its target to redo, a redo
        // moves its undo back.
        let mut undo: Vec<usize> = Vec::new();
        let mut redo: Vec<usize> = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let of = match &entry.kind {
                EntryKind::Apply => {
                    undo.push(index);
                    redo.clear();
                    continue;
                }
                EntryKind::Undo { of } | EntryKind::Redo { of } => kinds.get(of).copied(),
            };
            if let Some(at) = undo.iter().position(|&i| Some(i) == of) {
                undo.remove(at);
                redo.push(index);
            } else if let Some(at) = redo.iter().position(|&i| Some(i) == of) {
                redo.remove(at);
                undo.push(index);
            }
        }
        for index in undo {
            entries[index].undoable = true;
        }
        for index in redo {
            entries[index].redoable = true;
        }
        entries.reverse();
        Ok(entries)
    }

    /// Reverses entry `id`, or the newest undoable entry, and returns the rule list it was
    /// made with. Files gone or changed since are skipped and reported.
    pub fn undo(&self, id: Option<&str>, options: &ApplyOptions) -> Result<Outcome, Error> {
        let history = self.history()?;
        let target = match id {
            Some(id) => history
                .iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| Error::NotFound(id.to_owned()))?,
            None => history
                .iter()
                .find(|entry| entry.undoable)
                .ok_or(Error::NothingToUndo)?,
        };
        if matches!(target.state, EntryState::Interrupted { .. }) {
            return Err(Error::Interrupted(target.id.clone()));
        }
        if !target.undoable {
            return Err(Error::NotUndoable(target.id.clone()));
        }
        self.reverse(&target.id, options)
    }

    /// Reverses undo entry `id`, or the newest undo that no apply has followed. An `id` that
    /// is no longer redoable, because an apply followed or it was redone, is refused.
    pub fn redo(&self, id: Option<&str>, options: &ApplyOptions) -> Result<Outcome, Error> {
        let history = self.history()?;
        let target = match id {
            Some(id) => history
                .iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| Error::NotFound(id.to_owned()))?,
            None => history
                .iter()
                .find(|entry| entry.redoable)
                .ok_or(Error::NothingToRedo)?,
        };
        if matches!(target.state, EntryState::Interrupted { .. }) {
            return Err(Error::Interrupted(target.id.clone()));
        }
        if !target.redoable {
            return Err(Error::NotRedoable(target.id.clone()));
        }
        self.reverse(&target.id, options)
    }

    /// Deletes the oldest entries beyond [`KEEP`]. Interrupted ones stay until recovered.
    pub(crate) fn prune(&self) -> Result<(), Error> {
        let ids = self.ids()?;
        let excess = ids.len().saturating_sub(KEEP);
        for id in &ids[..excess] {
            let path = self.path(id);
            if let Some((_, Some(_))) = read_summary(&path)? {
                std::fs::remove_file(&path).map_err(crate::journal::io_error(&path))?;
            }
        }
        Ok(())
    }
}

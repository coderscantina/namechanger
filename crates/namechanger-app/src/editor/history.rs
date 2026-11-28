//! One undo stack for the window. Rule edits push the list as it was; renames will push their
//! journal entry (milestone 10), so `⌘Z` steps back through both in the order they happened.

use super::model::Rules;

/// What one undo step restores.
#[derive(Clone, Debug, PartialEq)]
pub enum UndoEntry {
    /// The rule list before an edit.
    Rules(Rules),
    /// A rename, by journal entry id. Undoing it reverts the rename through the journal.
    #[allow(dead_code, reason = "renames join the stack in milestone 10")]
    Rename(String),
}

/// Typing in one field is one step: an edit with the same key as the edit before it joins
/// that step instead of starting a new one.
pub type EditKey = (u64, &'static str);

#[derive(Default)]
pub struct History {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    last: Option<EditKey>,
}

/// The most steps kept. A rule list is small, so this costs little memory.
const LIMIT: usize = 500;

impl History {
    /// Records the list as it was before an edit. `key` names the field being typed in, so
    /// a run of keystrokes in it undoes as one step.
    pub fn record(&mut self, before: &Rules, key: Option<EditKey>) {
        if key.is_some() && key == self.last {
            return;
        }
        self.last = key;
        self.undo.push(UndoEntry::Rules(before.clone()));
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Ends a typing run, so the next keystroke in the same field starts a new step.
    pub fn break_run(&mut self) {
        self.last = None;
    }

    /// Takes the newest step and stores `current` for redo. `None` when there is nothing to
    /// undo.
    pub fn undo(&mut self, current: &Rules) -> Option<UndoEntry> {
        let entry = self.undo.pop()?;
        self.last = None;
        self.redo.push(Self::counterpart(&entry, current));
        Some(entry)
    }

    pub fn redo(&mut self, current: &Rules) -> Option<UndoEntry> {
        let entry = self.redo.pop()?;
        self.last = None;
        self.undo.push(Self::counterpart(&entry, current));
        Some(entry)
    }

    /// What goes on the other stack when `entry` is replayed: the state it replaces.
    fn counterpart(entry: &UndoEntry, current: &Rules) -> UndoEntry {
        match entry {
            UndoEntry::Rules(_) => UndoEntry::Rules(current.clone()),
            UndoEntry::Rename(id) => UndoEntry::Rename(id.clone()),
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_core::PartKind;
    use namechanger_core::rules::TextPart;

    fn with_text(rules: &Rules, text: &str) -> Rules {
        let mut rules = rules.clone();
        rules.insert_part(PartKind::Text(TextPart { text: text.into() }), None);
        rules
    }

    #[test]
    fn undo_and_redo_walk_the_steps() {
        let mut history = History::default();
        let start = Rules::default();
        let one = with_text(&start, "a");
        history.record(&start, None);
        let two = with_text(&one, "b");
        history.record(&one, None);
        assert_eq!(history.undo(&two), Some(UndoEntry::Rules(one.clone())));
        assert_eq!(history.undo(&one), Some(UndoEntry::Rules(start.clone())));
        assert_eq!(history.undo(&start), None);
        assert_eq!(history.redo(&start), Some(UndoEntry::Rules(one.clone())));
        assert_eq!(history.redo(&one), Some(UndoEntry::Rules(two)));
        assert!(!history.can_redo());
    }

    #[test]
    fn typing_in_one_field_is_one_step() {
        let mut history = History::default();
        let start = Rules::default();
        history.record(&start, Some((3, "text")));
        history.record(&with_text(&start, "a"), Some((3, "text")));
        history.record(&with_text(&start, "ab"), Some((3, "text")));
        assert_eq!(history.undo(&start), Some(UndoEntry::Rules(start.clone())));
        assert!(!history.can_undo());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut history = History::default();
        let start = Rules::default();
        history.record(&start, None);
        history.undo(&start);
        assert!(history.can_redo());
        history.record(&start, None);
        assert!(!history.can_redo());
    }
}

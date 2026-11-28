//! One undo stack for the window. Rule edits push the list as it was; renames push their
//! journal entry, so `⌘Z` steps back through both in the order they happened.
//!
//! A rename step is reversed on disk by the window, which can fail or skip files, so it moves
//! between the stacks only once that worked: [`History::renamed_back`] and
//! [`History::renamed_again`].

use super::model::Rules;

/// What one undo step restores.
#[derive(Clone, Debug, PartialEq)]
pub enum UndoEntry {
    /// The rule list before an edit.
    Rules(Rules),
    /// A rename, by journal entry id: on the undo stack the apply or redo to reverse, on the
    /// redo stack the undo entry to reverse.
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

    /// Records a rename by its journal entry id.
    pub fn record_rename(&mut self, id: String) {
        self.last = None;
        self.undo.push(UndoEntry::Rename(id));
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// The step `⌘Z` would take back.
    pub fn next_undo(&self) -> Option<&UndoEntry> {
        self.undo.last()
    }

    /// The step `⇧⌘Z` would replay.
    pub fn next_redo(&self) -> Option<&UndoEntry> {
        self.redo.last()
    }

    /// The newest rename was reversed on disk by journal entry `undo`; redo can reverse that.
    pub fn renamed_back(&mut self, undo: String) {
        if matches!(self.undo.last(), Some(UndoEntry::Rename(_))) {
            self.undo.pop();
            self.redo.push(UndoEntry::Rename(undo));
            self.last = None;
        }
    }

    /// The newest undone rename ran again as journal entry `redo`; undo can reverse that.
    pub fn renamed_again(&mut self, redo: String) {
        if matches!(self.redo.last(), Some(UndoEntry::Rename(_))) {
            self.redo.pop();
            self.undo.push(UndoEntry::Rename(redo));
            self.last = None;
        }
    }

    /// Drops the steps of a journal entry that was reversed elsewhere (the History sheet, the
    /// CLI), so `⌘Z` does not try it again.
    pub fn forget_rename(&mut self, id: &str) {
        let keep = |entry: &UndoEntry| !matches!(entry, UndoEntry::Rename(other) if other == id);
        self.undo.retain(keep);
        self.redo.retain(keep);
    }

    /// Ends a typing run, so the next keystroke in the same field starts a new step.
    pub fn break_run(&mut self) {
        self.last = None;
    }

    /// Takes the newest step when it is a rule edit and stores `current` for redo. `None` when
    /// there is nothing to undo or the newest step is a rename.
    pub fn undo(&mut self, current: &Rules) -> Option<Rules> {
        let Some(UndoEntry::Rules(_)) = self.undo.last() else {
            return None;
        };
        let Some(UndoEntry::Rules(rules)) = self.undo.pop() else {
            return None;
        };
        self.last = None;
        self.redo.push(UndoEntry::Rules(current.clone()));
        Some(rules)
    }

    pub fn redo(&mut self, current: &Rules) -> Option<Rules> {
        let Some(UndoEntry::Rules(_)) = self.redo.last() else {
            return None;
        };
        let Some(UndoEntry::Rules(rules)) = self.redo.pop() else {
            return None;
        };
        self.last = None;
        self.undo.push(UndoEntry::Rules(current.clone()));
        Some(rules)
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
        assert_eq!(history.undo(&two), Some(one.clone()));
        assert_eq!(history.undo(&one), Some(start.clone()));
        assert_eq!(history.undo(&start), None);
        assert_eq!(history.redo(&start), Some(one.clone()));
        assert_eq!(history.redo(&one), Some(two));
        assert!(!history.can_redo());
    }

    #[test]
    fn typing_in_one_field_is_one_step() {
        let mut history = History::default();
        let start = Rules::default();
        history.record(&start, Some((3, "text")));
        history.record(&with_text(&start, "a"), Some((3, "text")));
        history.record(&with_text(&start, "ab"), Some((3, "text")));
        assert_eq!(history.undo(&start), Some(start.clone()));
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

    #[test]
    fn renames_wait_for_the_disk() {
        let mut history = History::default();
        let start = Rules::default();
        history.record(&start, None);
        history.record_rename("apply-1".into());
        // A rename on top is not a rule edit; the window reverses it first.
        assert_eq!(history.undo(&start), None);
        assert_eq!(
            history.next_undo(),
            Some(&UndoEntry::Rename("apply-1".into()))
        );
        history.renamed_back("undo-1".into());
        assert_eq!(
            history.next_redo(),
            Some(&UndoEntry::Rename("undo-1".into()))
        );
        assert_eq!(history.undo(&start), Some(start.clone()));
        history.redo(&start);
        history.renamed_again("redo-1".into());
        assert_eq!(
            history.next_undo(),
            Some(&UndoEntry::Rename("redo-1".into()))
        );
        history.forget_rename("redo-1");
        assert_eq!(history.next_undo(), Some(&UndoEntry::Rules(start)));
    }
}

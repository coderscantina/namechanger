//! Undo, redo and recovery of renames through the journal, in the background. Each restores
//! the rule list the rename was made with and moves the batch's items to where they are now.
//!
//! `⌘Z` on a rename step undoes that journal entry; `⇧⌘Z` redoes the newest undo. The History
//! sheet undoes any undoable entry, also after a restart, and the recovery sheet resolves an
//! interrupted one.

use gpui::{AppContext, Context, Window};
use namechanger_core::{Preset, RuleList};
use namechanger_fs::{ApplyOptions, Entry, Outcome, Reason, Recovery, StepFailure};

use super::{Activity, Sheet, Workspace, open_journal};
use crate::batch::{Moves, find_moves};
use crate::editor::UndoEntry;
use crate::i18n::{self, Key, Language};

/// One operation on the journal.
#[derive(Clone, Debug)]
enum Op {
    /// The newest rename on the undo stack, by entry id.
    Undo(String),
    /// The newest undo on the redo stack, by entry id.
    Redo(String),
    /// An entry the History sheet undoes, not on the undo stack.
    UndoEntry(String),
    /// The newest undo the History sheet redoes, not on the redo stack.
    RedoNewest,
    Recover(String, Recovery),
}

struct Done {
    op: Op,
    outcome: Outcome,
    moves: Moves,
}

impl Workspace {
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        match self.editor.read(cx).next_undo() {
            Some(UndoEntry::Rename(id)) => self.run(Op::Undo(id), cx),
            _ => self.editor.update(cx, |editor, cx| editor.undo(cx)),
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        match self.editor.read(cx).next_redo() {
            Some(UndoEntry::Rename(id)) => self.run(Op::Redo(id), cx),
            _ => self.editor.update(cx, |editor, cx| editor.redo(cx)),
        }
    }

    /// Undo from the History sheet. The newest rename on the undo stack takes the `⌘Z` path,
    /// so the stack stays in step.
    pub(super) fn undo_entry(&mut self, id: String, cx: &mut Context<Self>) {
        let on_stack =
            matches!(self.editor.read(cx).next_undo(), Some(UndoEntry::Rename(top)) if top == id);
        self.run(
            if on_stack {
                Op::Undo(id)
            } else {
                Op::UndoEntry(id)
            },
            cx,
        );
    }

    pub(super) fn redo_newest(&mut self, id: String, cx: &mut Context<Self>) {
        let on_stack =
            matches!(self.editor.read(cx).next_redo(), Some(UndoEntry::Rename(top)) if top == id);
        self.run(
            if on_stack {
                Op::Redo(id)
            } else {
                Op::RedoNewest
            },
            cx,
        );
    }

    /// Resolves the first entry of the recovery sheet.
    pub(super) fn recover(&mut self, how: Recovery, cx: &mut Context<Self>) {
        let Some((Sheet::Recovery(entries), _)) = &self.sheet else {
            return;
        };
        let Some(entry) = entries.first() else {
            return;
        };
        self.run(Op::Recover(entry.id.clone(), how), cx);
    }

    /// Reads the journal for interrupted entries in the background and shows the recovery
    /// sheet when there are any.
    pub(super) fn check_recovery(&mut self, cx: &mut Context<Self>) {
        let work = cx.background_spawn(async move {
            open_journal()
                .ok()
                .and_then(|journal| journal.pending_recovery().ok())
                .unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let pending = work.await;
            if !pending.is_empty() {
                let _ = this.update(cx, |this, cx| this.show_recovery(pending, cx));
            }
        })
        .detach();
    }

    /// Shows the recovery sheet over anything else. Oldest first: they happened in that order.
    pub(super) fn show_recovery(&mut self, mut entries: Vec<Entry>, cx: &mut Context<Self>) {
        entries.reverse();
        self.close_presets(cx);
        let focus = cx.focus_handle();
        self.pending_focus = Some(focus.clone());
        self.sheet = Some((Sheet::Recovery(entries), focus));
        cx.notify();
    }

    pub(super) fn open_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = open_journal()
            .ok()
            .and_then(|journal| journal.history().ok())
            .unwrap_or_default();
        self.open_sheet(Sheet::History(entries), window, cx);
    }

    fn reload_history(&mut self) {
        if let Some((Sheet::History(entries), _)) = &mut self.sheet {
            *entries = open_journal()
                .ok()
                .and_then(|journal| journal.history().ok())
                .unwrap_or_default();
        }
    }

    fn run(&mut self, op: Op, cx: &mut Context<Self>) {
        if self.applying.is_some() || self.reversing.is_some() {
            return;
        }
        let items = self.batch.items().to_vec();
        self.before_reading = None;
        self.activity = Activity::Reversing(match op {
            Op::Undo(_) | Op::UndoEntry(_) => Key::Undoing,
            Op::Redo(_) | Op::RedoNewest => Key::Redoing,
            Op::Recover(..) => Key::Recovering,
        });
        let work = cx.background_spawn({
            let op = op.clone();
            async move {
                let journal = open_journal()?;
                let options = ApplyOptions::default();
                let outcome = match &op {
                    Op::Undo(id) | Op::UndoEntry(id) => journal.undo(Some(id), &options),
                    Op::Redo(id) => {
                        // Redo takes the newest undo; the stack's must be that one, or another
                        // window or the CLI changed the history meanwhile.
                        let newest = journal
                            .history()
                            .map_err(|error| error.to_string())?
                            .into_iter()
                            .find(|entry| entry.redoable)
                            .map(|entry| entry.id);
                        if newest.as_ref() != Some(id) {
                            return Err(String::new());
                        }
                        journal.redo(&options)
                    }
                    Op::RedoNewest => journal.redo(&options),
                    Op::Recover(id, how) => journal.recover(id, *how, &options),
                }
                .map_err(|error| error.to_string())?;
                let moves = find_moves(&items);
                Ok(Done { op, outcome, moves })
            }
        });
        self.reversing = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.reversed(op, result, cx));
        }));
        cx.notify();
    }

    fn reversed(&mut self, op: Op, result: Result<Done, String>, cx: &mut Context<Self>) {
        self.reversing = None;
        let language = i18n::language(cx);
        let done = match result {
            Ok(done) => done,
            Err(error) => {
                if let Op::Undo(id) | Op::Redo(id) = &op {
                    // The journal no longer allows this step (the CLI or another window undid
                    // it); drop it, so `⌘Z` moves on to the steps before it.
                    let id = id.clone();
                    self.editor
                        .update(cx, |editor, cx| editor.forget_rename(&id, cx));
                }
                self.activity = if error.is_empty() {
                    Activity::Failed(language.text(Key::HistoryChanged).to_owned())
                } else {
                    Activity::Failed(language.fill(Key::ReverseFailed, &[("error", &error)]))
                };
                self.reload_history();
                cx.notify();
                return;
            }
        };
        let rules: Option<RuleList> = Preset::from_toml(&done.outcome.preset)
            .ok()
            .map(|preset| preset.rules);
        let new_id = done.outcome.id.clone();
        // The editor reports the restored rules after this update, in its own form; the
        // result belongs to them.
        self.result_rules = Some(rules.as_ref().map_or_else(
            || self.rules.clone(),
            |list| crate::editor::model::Rules::from_list(list).to_list(),
        ));
        self.editor.update(cx, |editor, cx| match &done.op {
            Op::Undo(_) => editor.renamed_back(new_id, rules, cx),
            Op::Redo(_) => editor.renamed_again(new_id, rules, cx),
            Op::UndoEntry(id) => {
                editor.forget_rename(id, cx);
                if let Some(rules) = &rules {
                    editor.replace_rules(rules, cx);
                }
            }
            Op::RedoNewest | Op::Recover(..) => {
                if let Some(rules) = &rules {
                    editor.replace_rules(rules, cx);
                }
            }
        });
        let count = done.outcome.done as usize;
        let (one, other) = match &done.op {
            Op::Undo(_) | Op::UndoEntry(_) => (Key::UndoneOne, Key::UndoneOther),
            Op::Redo(_) | Op::RedoNewest => (Key::RedoneOne, Key::RedoneOther),
            Op::Recover(_, Recovery::Rollback) => (Key::RolledBackOne, Key::RolledBackOther),
            Op::Recover(_, Recovery::Finish) => (Key::FinishedOne, Key::FinishedOther),
        };
        self.activity = Activity::Reversed {
            done: language.count(one, other, count),
            skipped: done
                .outcome
                .skipped
                .iter()
                .map(|failure| skipped(failure, language))
                .collect(),
        };
        if let Op::Recover(id, _) = &done.op {
            let mut finished = false;
            if let Some((Sheet::Recovery(entries), _)) = &mut self.sheet {
                entries.retain(|entry| entry.id != *id);
                finished = entries.is_empty();
            }
            if finished {
                self.sheet = None;
                self.pending_focus = Some(self.focus.clone());
            }
        }
        self.batch.apply_moves(&done.moves);
        self.reload_history();
        self.evaluate_filters(cx);
        self.batch_changed(cx);
    }
}

/// A skipped step in words, by its file's name.
fn skipped(failure: &StepFailure, language: Language) -> String {
    let name = failure
        .from
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| failure.from.display().to_string());
    let target = failure
        .to
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match &failure.reason {
        Reason::Missing => language.fill(Key::SkipMissing, &[("name", &name)]),
        Reason::Changed => language.fill(Key::SkipChanged, &[("name", &name)]),
        Reason::TargetExists => {
            language.fill(Key::SkipTaken, &[("name", &name), ("target", &target)])
        }
        Reason::Io(error) => language.fill(
            Key::SkipIo,
            &[("name", &name), ("error", &error.to_string())],
        ),
    }
}

//! The preview pipeline: new names for the shown rows from the rule list.
//!
//! A name-only list over a batch the frame budget covers is composed right away on the main
//! thread ([`fast_path`]). Everything else runs on the background executor through
//! [`Latest`]: every request takes a new generation number, a newer request cancels the older
//! one's metadata load, and a result reaches the view only while its generation is the newest.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{AppContext, Context, Task};
use namechanger_core::{Composer, Context as ComposeContext, Folders, Item, NoMetadata, RowResult};
use namechanger_meta::{CancelToken, Meta, Progress};

/// The most rows a name-only list composes on the main thread. Composing and checking 10k
/// rows takes about 3 ms in a release build, so this stays well inside a 16 ms frame.
pub const SYNC_ROWS: usize = 20_000;

/// The newest generation and the task computing it.
#[derive(Default)]
pub struct Latest {
    newest: Arc<AtomicU64>,
    cancel: CancelToken,
    task: Option<Task<()>>,
}

/// Handed to background work so it can tell when a newer request made it pointless.
#[derive(Clone)]
pub struct Ticket {
    generation: u64,
    newest: Arc<AtomicU64>,
    cancel: CancelToken,
}

impl Ticket {
    /// Whether a newer request has started since this one.
    pub fn is_stale(&self) -> bool {
        self.newest.load(Ordering::Relaxed) != self.generation
    }

    /// Cancelled once a newer request starts, for metadata loads and hashes.
    pub fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }
}

impl Latest {
    /// Makes every running request stale without starting a new one, for results computed
    /// on the main thread.
    pub fn supersede(&mut self) {
        self.newest.fetch_add(1, Ordering::Relaxed);
        self.cancel.cancel();
        self.task = None;
    }

    /// Starts `work` on the background executor and hands its result to `apply` on the main
    /// thread, unless a newer request started meanwhile. `work` returns `None` when it noticed
    /// it was stale and stopped. Replacing the task drops the previous one.
    pub fn spawn<V, R>(
        &mut self,
        cx: &mut Context<V>,
        work: impl FnOnce(&Ticket) -> Option<R> + Send + 'static,
        apply: impl FnOnce(&mut V, R, &mut Context<V>) + 'static,
    ) where
        V: 'static,
        R: Send + 'static,
    {
        self.cancel.cancel();
        self.cancel = CancelToken::new();
        let generation = self.newest.fetch_add(1, Ordering::Relaxed) + 1;
        let ticket = Ticket {
            generation,
            newest: self.newest.clone(),
            cancel: self.cancel.clone(),
        };
        self.task = Some(cx.spawn(async move |this, cx| {
            let check = ticket.clone();
            let result = cx.background_spawn(async move { work(&ticket) }).await;
            if let Some(result) = result.filter(|_| !check.is_stale()) {
                // The view may be gone by now, then there is nothing to show the result in.
                let _ = this.update(cx, |view, cx| apply(view, result, cx));
            }
        }));
    }
}

/// Whether this list and batch can be composed on the main thread within a frame.
pub fn fast_path(composer: &Composer, rows: usize) -> bool {
    composer.fields().is_empty() && rows <= SYNC_ROWS
}

/// New names for `items`: loads the metadata fields the list needs first, with progress, then
/// composes and checks conflicts. `None` when cancelled.
pub fn compute(
    composer: &Composer,
    items: &[Item],
    folders: &Folders,
    context: &ComposeContext,
    meta: &Meta,
    cancel: &CancelToken,
    progress: &(dyn Fn(Progress) + Sync),
) -> Option<Vec<RowResult>> {
    if composer.fields().is_empty() {
        return Some(composer.preview(items, &NoMetadata, folders, context));
    }
    meta.load(items, composer.fields(), cancel, progress).ok()?;
    if cancel.is_cancelled() {
        return None;
    }
    Some(composer.preview(items, meta, folders, context))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use jiff::Timestamp;
    use jiff::tz::TimeZone;
    use namechanger_core::metadata::FileField;
    use namechanger_core::rules::{FilePart, TextPart};
    use namechanger_core::{Part, PartKind, RuleList};
    use namechanger_fs::ImportOptions;

    fn items(dir: &std::path::Path) -> Vec<Item> {
        let mut found = Vec::new();
        namechanger_fs::import(
            &[dir],
            ImportOptions::default(),
            &mut Default::default(),
            &CancelToken::new(),
            |items| found.extend(items),
        )
        .expect("not cancelled");
        namechanger_fs::sort(&mut found, namechanger_fs::SortBy::Name, false);
        found
    }

    #[test]
    fn metadata_lists_load_their_fields_with_progress() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.txt"), "12345").expect("write");
        std::fs::write(dir.path().join("b.txt"), "1").expect("write");
        let items = items(dir.path());
        let mut rules = RuleList::default();
        rules
            .parts
            .insert(1, Part::new(PartKind::Text(TextPart { text: " ".into() })));
        rules.parts.insert(
            2,
            Part::new(PartKind::File(FilePart {
                field: FileField::Kind,
                format: None,
                size_unit: None,
                fallback: "none".into(),
            })),
        );
        let composer = Composer::new(&rules);
        assert!(!fast_path(&composer, items.len()));
        let context = ComposeContext::new(Timestamp::now(), TimeZone::UTC);
        let seen = Mutex::new(Vec::new());
        let rows = compute(
            &composer,
            &items,
            &Folders::default(),
            &context,
            &Meta::new(),
            &CancelToken::new(),
            &|progress| seen.lock().expect("lock").push(progress.files_done),
        )
        .expect("not cancelled");
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|row| row.name().starts_with("a ") || row.name().starts_with("b "))
        );
        assert_eq!(seen.lock().expect("lock").iter().max(), Some(&2));
    }

    #[test]
    fn a_cancelled_load_gives_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.txt"), "1").expect("write");
        let items = items(dir.path());
        let mut rules = RuleList::default();
        rules.parts.insert(
            1,
            Part::new(PartKind::File(FilePart {
                field: FileField::Kind,
                format: None,
                size_unit: None,
                fallback: String::new(),
            })),
        );
        let cancel = CancelToken::new();
        cancel.cancel();
        let context = ComposeContext::new(Timestamp::now(), TimeZone::UTC);
        let rows = compute(
            &Composer::new(&rules),
            &items,
            &Folders::default(),
            &context,
            &Meta::new(),
            &cancel,
            &|_| {},
        );
        assert!(rows.is_none());
    }
}

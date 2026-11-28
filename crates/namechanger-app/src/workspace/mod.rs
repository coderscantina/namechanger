//! The main window: the rule list on the left, the file list with its filter chips and Apply
//! bar on the right, the inspector as a collapsible panel beside it, and the sheets (settings,
//! history, recovery) over everything. An empty window is one drop target with a sentence and
//! an Open button.
//!
//! The window holds the [`RuleList`] and recomputes the preview whenever it or the batch
//! changes, see [`crate::preview`]. Undo, redo and recovery of renames run through the journal,
//! see [`reverse`].

mod reverse;
mod sheets;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, ClickEvent, Context, Entity, ExternalPaths, FocusHandle, Focusable,
    FontWeight, KeyBinding, PathPromptOptions, Subscription, Task, Window, WindowAppearance,
    actions, canvas, div, prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu;
use gpui_component::{Disableable, Icon, Selectable, Sizable};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::{
    Composer, Conflict, Context as ComposeContext, Field, NoMetadata, Preset, RowResult, RuleList,
    Status,
};
use namechanger_fs::{ApplyOptions, Entry, Journal, NamingSettings, SortBy};
use namechanger_meta::{CancelToken, Meta};

use crate::batch::Batch;
use crate::editor::{self, EditorEvent, Files, RuleEditor};
use crate::file_list::{FileList, FileListEvent};
use crate::filters::{self, FilterBar, FilterEvent};
use crate::i18n::{self, Key};
use crate::inspector::{Inspector, InspectorEvent};
use crate::presets::{PresetEvent, PresetPanel, TogglePresets};
use crate::preview::{self, Latest};
use crate::settings::{LanguageChoice, Settings, ThemeChoice};
use crate::theme::{
    self, APPLY_BAR, AccentId, HEADER, INSPECTOR_WIDTH, RADIUS, RULES_WIDTH, TEXT_BASE, TEXT_SM,
};

actions!(
    app,
    [
        Open,
        Apply,
        FocusFilter,
        OpenSettings,
        OpenHistory,
        CloseSheet,
        MakeUnique,
        ToggleSubfolders,
        ToggleHidden,
        ToggleIncludeFolders,
        RecoverRollback,
        RecoverFinish,
        ToggleInspector,
        NextConflict,
        SortByName,
        SortByModified,
        SortBySize,
        SortByKind,
        ReverseSort,
        ThemeSystem,
        ThemeDark,
        ThemeLight,
        LanguageSystem,
        LanguageEnglish,
        LanguageGerman,
        AccentLagoon,
        AccentIris,
        AccentFlamingo,
        AccentLime,
        AccentTangerine,
        AccentCobalt,
    ]
);

const SHEET: &str = "Sheet";

/// The narrowest window that docks the inspector beside the list; below it the inspector
/// floats over the list.
const DOCK_INSPECTOR: gpui::Pixels = px(1180.);

/// How often the window picks up imported items and progress while work runs.
const POLL: Duration = Duration::from_millis(50);

/// Binds the window's keys. Call once per app run.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-o", Open, None),
        KeyBinding::new("cmd-enter", Apply, None),
        KeyBinding::new("cmd-f", FocusFilter, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-y", OpenHistory, None),
        KeyBinding::new("cmd-i", ToggleInspector, None),
        KeyBinding::new("cmd-'", NextConflict, None),
        KeyBinding::new("escape", CloseSheet, Some(SHEET)),
    ]);
}

/// What the Apply bar reports on its left, besides the file count.
#[derive(Clone, Debug, PartialEq)]
enum Activity {
    Idle,
    Importing,
    Reading {
        done: u64,
        total: u64,
    },
    Applying {
        done: u64,
        total: u64,
    },
    Applied(u64),
    Failed(String),
    ImportErrors(usize),
    /// An undo, redo or recovery is running.
    Reversing(Key),
    /// An undo, redo or recovery finished: what it did, and each skipped file in words.
    Reversed {
        done: String,
        skipped: Vec<String>,
    },
}

/// The sheet over the window, with the focus it holds.
enum Sheet {
    Settings,
    History(Vec<Entry>),
    /// Interrupted entries, oldest decision first.
    Recovery(Vec<Entry>),
}

/// Progress written by worker threads and read by the window: done and total.
#[derive(Default)]
struct Counter(AtomicU64, AtomicU64);

impl Counter {
    fn set(&self, done: u64, total: u64) {
        self.0.store(done, Ordering::Relaxed);
        self.1.store(total, Ordering::Relaxed);
    }

    fn get(&self) -> (u64, u64) {
        (
            self.0.load(Ordering::Relaxed),
            self.1.load(Ordering::Relaxed),
        )
    }
}

/// The preview of the shown rows and what the Apply bar counts in it.
#[derive(Default)]
struct Preview {
    rows: Arc<[RowResult]>,
    renamed: usize,
    conflicts: usize,
    /// Conflicts Make unique resolves: names that clash with another row or a staying entry.
    clashes: usize,
}

/// Why an apply did not run to the end.
enum Applied {
    /// Interrupted entries wait for a decision first.
    Pending(Vec<Entry>),
    /// A step failed after earlier ones ran, in entry `.0`.
    Stopped(String, String),
    /// Nothing ran.
    Failed(String),
}

fn open_journal() -> Result<Journal, String> {
    let dir = namechanger_fs::data_dir().ok_or_else(|| "no data folder".to_owned())?;
    Journal::open(&dir).map_err(|error| error.to_string())
}

/// The crash test hook: `NAMECHANGER_CRASH_AFTER=<steps>` makes the next apply exit the process
/// after that many steps, as a crash would. Only in debug builds or with the control socket.
fn crash_after() -> Option<u64> {
    if !(cfg!(debug_assertions) || crate::control::enabled()) {
        return None;
    }
    std::env::var("NAMECHANGER_CRASH_AFTER").ok()?.parse().ok()
}

pub struct Workspace {
    batch: Batch,
    /// The list the editor holds, as of its last change.
    rules: RuleList,
    /// The original stem of every shown item, for the editor's scan and pick by example.
    stems: Arc<[String]>,
    /// Whether the preview being read loads checksums, so Hash rows show the progress.
    hashing: bool,
    context: ComposeContext,
    meta: Arc<Meta>,
    preview: Preview,
    latest: Latest,
    files: Entity<FileList>,
    editor: Entity<RuleEditor>,
    filter_input: Entity<InputState>,
    filter_bar: Entity<FilterBar>,
    /// The background evaluation of filters that read metadata, and its cancel.
    filtering: Option<(CancelToken, Task<()>)>,
    presets: Option<(Entity<PresetPanel>, Subscription)>,
    /// The settings sheet's field for a new double extension.
    extension_input: Entity<InputState>,
    inspector: Entity<Inspector>,
    /// Whether the inspector is docked beside the list in a wide window.
    inspector_open: bool,
    /// Whether the inspector floats over the list in a window too narrow to dock it.
    inspector_float: bool,
    /// Whether the window was too narrow to dock the inspector at the last render.
    narrow: bool,
    settings: Settings,
    sheet: Option<(Sheet, FocusHandle)>,
    activity: Activity,
    /// What the Apply bar said before metadata reading took the line over.
    before_reading: Option<Activity>,
    /// The rules a rename, undo or redo result was reported with. A rule edit away from them
    /// clears the result line, because `⌘Z` then takes back the edit, not the rename.
    result_rules: Option<RuleList>,
    progress: Arc<Counter>,
    import: Option<(CancelToken, Task<()>)>,
    applying: Option<Task<()>>,
    /// An undo, redo or recovery on the journal.
    reversing: Option<Task<()>>,
    poll: Option<Task<()>>,
    /// When the last rule edit arrived and how long its compose took, until
    /// the frame that shows it is painted. Printed with `NAMECHANGER_TIMING=1`.
    typed: Option<(Instant, Duration)>,
    /// How long the last main-thread `Composer::preview` took, for the same timing line.
    preview_time: Duration,
    focus: FocusHandle,
    /// Focus to move on the next render, for changes that happen without a window at hand.
    pending_focus: Option<FocusHandle>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        settings: Settings,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language = i18n::language(cx);
        let rules = RuleList::default();
        let files = cx.new(|cx| FileList::new(window, cx));
        let filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language.text(Key::FilterPlaceholder))
        });
        let extension_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language.text(Key::ExtensionPlaceholder))
        });
        let filter_bar = cx.new(|_| FilterBar::default());
        let meta = Arc::new(Meta::new());
        let mut context = ComposeContext::new(Timestamp::now(), TimeZone::system());
        context.extensions.double = settings.naming.double_extensions.clone();
        let editor = cx.new(|cx| {
            let mut editor = RuleEditor::new(&rules, meta.clone(), cx);
            editor.set_extensions(context.extensions.clone());
            editor
        });
        let inspector = cx.new(|_| Inspector::new(meta.clone()));

        let subscriptions = vec![
            cx.subscribe(
                &editor,
                |this, editor, event: &EditorEvent, cx| match event {
                    EditorEvent::Changed => {
                        let typed = Instant::now();
                        this.rules = editor.read(cx).rule_list();
                        this.forget_stale_result();
                        if let Some((panel, _)) = &this.presets {
                            let rules = this.rules.clone();
                            panel.update(cx, |panel, _| panel.set_rules(rules));
                        }
                        this.recompute(cx);
                        this.update_marks(cx);
                        this.typed = Some((typed, typed.elapsed()));
                    }
                    EditorEvent::Expanded => this.update_marks(cx),
                },
            ),
            cx.subscribe_in(
                &inspector,
                window,
                |this, _, InspectorEvent::AddField(field), window, cx| {
                    this.add_field(*field, window, cx);
                },
            ),
            cx.subscribe_in(
                &filter_input,
                window,
                |this, input, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        let text = input.read(cx).value().to_string();
                        this.batch.set_filter(&text);
                        this.batch_changed(cx);
                    }
                },
            ),
            cx.subscribe_in(
                &filter_bar,
                window,
                |this, _, event: &FilterEvent, window, cx| match event {
                    FilterEvent::Changed(conditions) => {
                        this.batch.set_conditions(conditions.clone());
                        this.evaluate_filters(cx);
                        this.batch_changed(cx);
                    }
                    // The removed chip may have held the focus; the window keeps its keys.
                    FilterEvent::Removed => window.focus(&this.focus, cx),
                },
            ),
            cx.subscribe_in(
                &extension_input,
                window,
                |this, input, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        let text = input.read(cx).value().to_string();
                        if let Some(extension) = NamingSettings::double_extension(&text) {
                            input.update(cx, |input, cx| input.set_value("", window, cx));
                            this.change_settings(
                                |s| {
                                    if !s.naming.double_extensions.contains(&extension) {
                                        s.naming.double_extensions.push(extension);
                                    }
                                },
                                window,
                                cx,
                            );
                        }
                    }
                },
            ),
            cx.subscribe(&files, |this, _, event: &FileListEvent, cx| match event {
                FileListEvent::Selected(index) => this.show_in_inspector(*index, cx),
                FileListEvent::Sort(by) => this.sort_by(*by, cx),
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                this.apply_theme(window, cx);
            }),
            // gpui has no notification for the reduce motion switch, and changing it means
            // leaving the app for System Settings, so it is read again on coming back.
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    cx.set_reduce_motion(crate::system::reduce_motion());
                }
            }),
        ];

        let mut workspace = Self {
            batch: Batch::default(),
            rules,
            stems: Arc::from([]),
            hashing: false,
            context,
            meta,
            preview: Preview::default(),
            latest: Latest::default(),
            files,
            editor,
            filter_input,
            filter_bar,
            filtering: None,
            presets: None,
            extension_input,
            inspector,
            inspector_open: true,
            inspector_float: false,
            narrow: false,
            settings,
            sheet: None,
            activity: Activity::Idle,
            before_reading: None,
            result_rules: None,
            progress: Arc::default(),
            import: None,
            applying: None,
            reversing: None,
            poll: None,
            typed: None,
            preview_time: Duration::ZERO,
            focus: cx.focus_handle(),
            pending_focus: None,
            _subscriptions: subscriptions,
        };
        workspace.apply_theme(window, cx);
        window.focus(&workspace.focus, cx);
        if !paths.is_empty() {
            workspace.import(paths, cx);
        }
        workspace.check_recovery(cx);
        workspace
    }

    // Rules

    fn add_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.add_field(field, window, cx));
    }

    /// Highlights what the open Smart Extract row finds in every name, and counts the names.
    fn update_marks(&mut self, cx: &mut Context<Self>) {
        let highlight = self.editor.read(cx).highlight();
        let (marks, matches) = match highlight {
            Some((extractor, edge)) => {
                let marks: Arc<[Option<std::ops::Range<usize>>]> = self
                    .stems
                    .iter()
                    .map(|stem| {
                        extractor.extract(stem, edge).map(|found| {
                            let start = found.as_ptr() as usize - stem.as_ptr() as usize;
                            start..start + found.len()
                        })
                    })
                    .collect();
                let count = marks.iter().filter(|mark| mark.is_some()).count();
                (Some(marks), Some((count, self.stems.len())))
            }
            None => (None, None),
        };
        self.files
            .update(cx, |files, cx| files.set_marks(marks, cx));
        self.editor
            .update(cx, |editor, cx| editor.set_matches(matches, cx));
    }

    /// Tells the editor which names it works on and which file is selected.
    fn update_editor_files(&mut self, selected: Option<usize>, cx: &mut Context<Self>) {
        let selected = selected.and_then(|index| {
            self.batch
                .shown()
                .get(index)
                .cloned()
                .map(|item| (item, index))
        });
        let files = Files {
            stems: self.stems.clone(),
            selected,
        };
        self.editor
            .update(cx, |editor, cx| editor.set_files(files, cx));
    }

    // Preview

    /// Composes the shown rows again: on the main thread when the list is name-only and the
    /// batch small enough, else in the background with the metadata the list needs.
    fn recompute(&mut self, cx: &mut Context<Self>) {
        let composer = Composer::new(&self.rules);
        self.editor
            .update(cx, |editor, cx| editor.set_errors(composer.errors(), cx));
        self.hashing = composer
            .fields()
            .iter()
            .any(|field| matches!(field, Field::Hash(_)));
        self.context.now = Timestamp::now();
        self.context.locale = i18n::language(cx).locale();
        let shown = self.batch.shown().clone();
        if preview::fast_path(&composer, shown.len()) {
            self.latest.supersede();
            if matches!(self.activity, Activity::Reading { .. }) {
                self.activity = self.before_reading.take().unwrap_or(Activity::Idle);
            }
            self.editor
                .update(cx, |editor, cx| editor.set_hashing(None, cx));
            let started = Instant::now();
            let rows = composer.preview(&shown, &NoMetadata, self.batch.folders(), &self.context);
            self.preview_time = started.elapsed();
            self.show_preview(rows, cx);
            return;
        }
        let reads = !composer.fields().is_empty();
        let folders = self.batch.folders().clone();
        let context = self.context.clone();
        let meta = self.meta.clone();
        let progress = self.progress.clone();
        progress.set(0, shown.len() as u64);
        let for_apply = shown.clone();
        self.latest.spawn(
            cx,
            move |ticket| {
                preview::compute(
                    &composer,
                    &shown,
                    &folders,
                    &context,
                    &meta,
                    ticket.cancel_token(),
                    &|done| progress.set(done.files_done as u64, done.files_total as u64),
                )
            },
            move |this: &mut Self, rows, cx| {
                // Rows for a batch that changed meanwhile are dropped; its own recompute runs.
                if Arc::ptr_eq(&for_apply, this.batch.shown()) {
                    if matches!(this.activity, Activity::Reading { .. }) {
                        this.activity = this.before_reading.take().unwrap_or(Activity::Idle);
                        this.editor
                            .update(cx, |editor, cx| editor.set_hashing(None, cx));
                    }
                    this.show_preview(rows, cx);
                }
            },
        );
        if reads {
            let before = std::mem::replace(
                &mut self.activity,
                Activity::Reading {
                    done: 0,
                    total: self.batch.shown().len() as u64,
                },
            );
            // The result of a rename or undo comes back once the metadata is read.
            if !matches!(before, Activity::Idle | Activity::Reading { .. }) {
                self.before_reading = Some(before);
            }
            self.start_poll(cx);
        }
    }

    fn show_preview(&mut self, rows: Vec<RowResult>, cx: &mut Context<Self>) {
        let (renamed, conflicts, clashes) =
            rows.iter()
                .fold((0, 0, 0), |(renamed, conflicts, clashes), row| {
                    let clash = row
                        .conflicts()
                        .iter()
                        .any(|conflict| matches!(conflict, Conflict::Duplicate | Conflict::Exists));
                    (
                        renamed + usize::from(row.is_renamed()),
                        conflicts + usize::from(row.status() == Status::Conflict),
                        clashes + usize::from(clash),
                    )
                });
        let rows: Arc<[RowResult]> = rows.into();
        self.files
            .update(cx, |files, cx| files.set_previews(rows.clone(), cx));
        let old = std::mem::replace(
            &mut self.preview,
            Preview {
                rows,
                renamed,
                conflicts,
                clashes,
            },
        );
        // Freeing 10k names costs the frame about a millisecond; the background can do it.
        cx.background_spawn(async move { drop(old) }).detach();
        cx.notify();
    }

    /// The batch's rows changed: new names to the list, then a new preview.
    fn batch_changed(&mut self, cx: &mut Context<Self>) {
        let extensions = &self.context.extensions;
        self.stems = self
            .batch
            .shown()
            .iter()
            .zip(self.batch.names().iter())
            .map(|(item, name)| extensions.split(name, item.kind).0.to_owned())
            .collect();
        let names = self.batch.names().clone();
        let sort = self.batch.sort();
        self.files.update(cx, |files, cx| {
            files.set_names(names, cx);
            files.set_sort(sort, cx);
        });
        self.recompute(cx);
        self.update_marks(cx);
        // The selected row may be another file now, or the same one renamed.
        let selected = self.files.read(cx).selected();
        self.show_in_inspector(selected, cx);
        cx.notify();
    }

    fn sort_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let (current, descending) = self.batch.sort();
        let descending = current == by && !descending;
        self.batch.set_sort(by, descending);
        self.batch_changed(cx);
    }

    fn show_in_inspector(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let item = index.and_then(|index| self.batch.shown().get(index).cloned());
        self.inspector
            .update(cx, |inspector, cx| inspector.show(item, cx));
        self.update_editor_files(index, cx);
    }

    // Import

    fn open_panel(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(i18n::t(cx, Key::OpenPrompt).into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await {
                let _ = this.update(cx, |this, cx| this.import(paths, cx));
            }
        })
        .detach();
    }

    /// Imports `paths` on the background executor. Items stream into the list as folders
    /// are read.
    pub fn import(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.batch.add_roots(&paths);
        self.run_import(paths, cx);
    }

    /// Imports every path the user added again with the current import options.
    fn reimport(&mut self, cx: &mut Context<Self>) {
        if self.batch.roots().is_empty() || self.applying.is_some() || self.reversing.is_some() {
            return;
        }
        let roots = self.batch.roots().to_vec();
        self.batch.clear();
        self.meta.clear();
        self.batch_changed(cx);
        self.run_import(roots, cx);
    }

    fn run_import(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if let Some((cancel, _)) = self.import.take() {
            cancel.cancel();
        }
        let cancel = CancelToken::new();
        let found: Arc<Mutex<Vec<namechanger_core::Item>>> = Arc::default();
        let mut seen = self.batch.seen().clone();
        let options = self.settings.import.options();
        let worker = {
            let found = found.clone();
            let cancel = cancel.clone();
            cx.background_spawn(async move {
                namechanger_fs::import(&paths, options, &mut seen, &cancel, |items| {
                    found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend(items);
                })
                .map(|report| report.errors.len())
                .unwrap_or(0)
            })
        };
        self.activity = Activity::Importing;
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let take = |found: &Mutex<Vec<namechanger_core::Item>>| {
                std::mem::take(&mut *found.lock().unwrap_or_else(PoisonError::into_inner))
            };
            let mut worker = std::pin::pin!(worker);
            let errors = loop {
                let tick = cx.background_executor().timer(POLL);
                match futures_lite_select(&mut worker, tick).await {
                    Some(errors) => break errors,
                    None => {
                        let items = take(&found);
                        if !items.is_empty() {
                            let _ = this.update(cx, |this, cx| this.add_items(items, cx));
                        }
                    }
                }
            };
            let items = take(&found);
            let _ = this.update(cx, |this, cx| {
                this.add_items(items, cx);
                this.import = None;
                this.activity = if errors > 0 {
                    Activity::ImportErrors(errors)
                } else {
                    Activity::Idle
                };
                cx.notify();
            });
        });
        self.import = Some((cancel, task));
    }

    fn add_items(&mut self, items: Vec<namechanger_core::Item>, cx: &mut Context<Self>) {
        let was_empty = self.batch.is_empty();
        if self.batch.add(items) > 0 {
            self.evaluate_filters(cx);
            self.batch_changed(cx);
            if was_empty {
                let focus = self.files.focus_handle(cx);
                self.pending_focus = Some(focus);
            }
        }
    }

    // Filters

    /// Evaluates the filters that read metadata (kind, date taken) over every item in the
    /// background, then shows the rows that pass. A newer evaluation cancels an older one.
    fn evaluate_filters(&mut self, cx: &mut Context<Self>) {
        if let Some((cancel, _)) = self.filtering.take() {
            cancel.cancel();
        }
        let Some(conditions) = self.batch.slow_conditions() else {
            return;
        };
        let conditions = conditions.to_vec();
        let items = self.batch.items().to_vec();
        let meta = self.meta.clone();
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let work = cx.background_spawn(async move {
            let fields = namechanger_fs::filter_fields(&conditions);
            meta.load(&items, &fields, &token, &|_| {}).ok()?;
            let kept = namechanger_fs::filter(&items, &conditions, &*meta).kept;
            Some(
                kept.into_iter()
                    .map(|at| items[at].path.clone())
                    .collect::<HashSet<_>>(),
            )
        });
        let task = cx.spawn(async move |this, cx| {
            if let Some(passed) = work.await {
                let _ = this.update(cx, |this, cx| {
                    this.filtering = None;
                    this.batch.set_passed(passed);
                    this.batch_changed(cx);
                });
            }
        });
        self.filtering = Some((cancel, task));
    }

    fn filter_action(
        &mut self,
        add: impl FnOnce(&mut FilterBar, &mut Window, &mut Context<FilterBar>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.batch.is_empty() && self.import.is_none() {
            return;
        }
        self.filter_bar.update(cx, |bar, cx| add(bar, window, cx));
        cx.notify();
    }

    // Apply

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.preview.conflicts > 0 {
            self.next_conflict(cx);
            return;
        }
        if self.preview.renamed == 0
            || self.applying.is_some()
            || self.reversing.is_some()
            || self.filtering.is_some()
            || self.latest_pending()
        {
            return;
        }
        let items = self.batch.shown().clone();
        let rows = self.preview.rows.clone();
        let folders = self.batch.folders().clone();
        let preset = Preset {
            name: String::new(),
            rules: self.rules.clone(),
        }
        .to_toml();
        let progress = self.progress.clone();
        progress.set(0, self.preview.renamed as u64);
        self.before_reading = None;
        self.activity = Activity::Applying {
            done: 0,
            total: self.preview.renamed as u64,
        };
        let crash_after = crash_after();
        let work = cx.background_spawn(async move {
            let journal = open_journal().map_err(Applied::Failed)?;
            // An interrupted apply is resolved before anything else renames.
            let pending = journal
                .pending_recovery()
                .map_err(|error| Applied::Failed(error.to_string()))?;
            if !pending.is_empty() {
                return Err(Applied::Pending(pending));
            }
            let id = journal.new_id();
            let plan = namechanger_core::build_plan(&items, &rows, &folders, &id)
                .map_err(|error| Applied::Failed(error.to_string()))?;
            let report_progress = |step: namechanger_fs::Progress| {
                progress.set(step.done, step.total);
            };
            let options = ApplyOptions {
                progress: Some(&report_progress),
                crash_after,
            };
            match journal.apply(&id, &items, &plan, &preset, &options) {
                Ok(report) => Ok((id, report.items)),
                Err(namechanger_fs::Error::Crashed(steps)) => {
                    // The test hook: leave the journal as a killed process would.
                    eprintln!("test crash after {steps} steps");
                    std::process::exit(101);
                }
                Err(error @ namechanger_fs::Error::Stopped { .. }) => {
                    Err(Applied::Stopped(id, error.to_string()))
                }
                Err(error) => Err(Applied::Failed(error.to_string())),
            }
        });
        self.applying = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.applied(result, cx));
        }));
        self.start_poll(cx);
        cx.notify();
    }

    /// Whether a background preview has not arrived yet, so the shown rows are not final.
    fn latest_pending(&self) -> bool {
        self.preview.rows.len() != self.batch.shown().len()
    }

    fn applied(&mut self, result: Result<(String, u64), Applied>, cx: &mut Context<Self>) {
        self.applying = None;
        let rows = self.preview.rows.clone();
        let (journal_id, activity) = match result {
            Ok((id, items)) => (Some(id), Activity::Applied(items)),
            Err(Applied::Pending(entries)) => {
                self.activity = Activity::Idle;
                self.show_recovery(entries, cx);
                return;
            }
            // Steps before the failing one ran; the entry can be undone like any other.
            Err(Applied::Stopped(id, error)) => (Some(id), Activity::Failed(error)),
            Err(Applied::Failed(error)) => (None, Activity::Failed(error)),
        };
        self.activity = activity;
        self.result_rules = Some(self.rules.clone());
        let Some(id) = journal_id else {
            cx.notify();
            return;
        };
        self.editor
            .update(cx, |editor, cx| editor.record_rename(id, cx));
        // The batch follows what is on disk: all renames, or those before a failing step.
        let moves = if matches!(self.activity, Activity::Applied(_)) {
            self.batch.moves_of(&rows)
        } else {
            crate::batch::find_moves(self.batch.items())
        };
        self.batch.apply_moves(&moves);
        self.evaluate_filters(cx);
        self.batch_changed(cx);
    }

    /// Clears a rename, undo or redo result once the rules moved away from the ones it was
    /// made with.
    fn forget_stale_result(&mut self) {
        if self.result_rules.as_ref() == Some(&self.rules) {
            return;
        }
        let stale = |activity: &Activity| {
            matches!(activity, Activity::Applied(_) | Activity::Reversed { .. })
        };
        if stale(&self.activity) {
            self.activity = Activity::Idle;
        }
        if self.before_reading.as_ref().is_some_and(stale) {
            self.before_reading = None;
        }
    }

    fn next_conflict(&mut self, cx: &mut Context<Self>) {
        let found = self
            .files
            .update(cx, |files, cx| files.select_next_conflict(cx));
        if found {
            let focus = self.files.focus_handle(cx);
            self.pending_focus = Some(focus);
        }
    }

    /// Redraws while a metadata read or an apply reports progress.
    fn start_poll(&mut self, cx: &mut Context<Self>) {
        if self.poll.is_some() {
            return;
        }
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let running = this.update(cx, |this, cx| {
                    let (done, total) = this.progress.get();
                    if this.hashing && matches!(this.activity, Activity::Reading { .. }) {
                        this.editor.update(cx, |editor, cx| {
                            editor.set_hashing(Some((done, total)), cx);
                        });
                    }
                    match &mut this.activity {
                        Activity::Reading { done: d, total: t }
                        | Activity::Applying { done: d, total: t } => {
                            (*d, *t) = (done, total);
                            cx.notify();
                            true
                        }
                        _ => false,
                    }
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
            let _ = this.update(cx, |this, _| this.poll = None);
        }));
    }

    // Settings

    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The window chrome follows the chosen theme, not only the system.
        cx.set_window_appearance(match self.settings.theme {
            ThemeChoice::System => None,
            ThemeChoice::Dark => Some(WindowAppearance::Dark),
            ThemeChoice::Light => Some(WindowAppearance::Light),
        });
        let dark = match self.settings.theme {
            ThemeChoice::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
        };
        let current = theme::tokens(cx);
        if current.dark != dark || current.accent_id != self.settings.accent {
            theme::apply(dark, self.settings.accent, cx);
        }
    }

    fn change_settings(
        &mut self,
        change: impl FnOnce(&mut Settings),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.settings.clone();
        change(&mut self.settings);
        self.settings.save();
        if self.settings.naming.double_extensions != before.naming.double_extensions {
            self.context.extensions.double = self.settings.naming.double_extensions.clone();
            let extensions = self.context.extensions.clone();
            self.editor
                .update(cx, |editor, _| editor.set_extensions(extensions));
            self.batch_changed(cx);
        }
        if self.settings.import != before.import {
            self.reimport(cx);
        }
        let language = self.settings.language.resolve();
        if language != i18n::language(cx) {
            cx.set_global(language);
            self.filter_input.update(cx, |input, cx| {
                input.set_placeholder(language.text(Key::FilterPlaceholder), window, cx);
            });
            self.extension_input.update(cx, |input, cx| {
                input.set_placeholder(language.text(Key::ExtensionPlaceholder), window, cx);
            });
            self.editor.update(cx, |editor, cx| editor.relocalize(cx));
            self.recompute(cx);
        }
        self.apply_theme(window, cx);
        cx.refresh_windows();
    }

    fn open_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        // A pending recovery decision stays on top until it is made or put off.
        if matches!(self.sheet, Some((Sheet::Recovery(_), _))) {
            return;
        }
        self.close_presets(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.sheet = Some((sheet, focus));
        cx.notify();
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    // Presets

    fn toggle_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.presets.is_some() {
            self.close_presets(cx);
            window.focus(&self.focus, cx);
            return;
        }
        if (self.batch.is_empty() && self.import.is_none()) || self.sheet.is_some() {
            return;
        }
        let rules = self.rules.clone();
        let panel = cx.new(|cx| PresetPanel::new(rules, window, cx));
        let subscription = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &PresetEvent, window, cx| match event {
                PresetEvent::Apply(preset) => {
                    let rules = preset.rules.clone();
                    this.editor
                        .update(cx, |editor, cx| editor.replace_rules(&rules, cx));
                }
                PresetEvent::Close => {
                    this.close_presets(cx);
                    window.focus(&this.focus, cx);
                }
            },
        );
        self.presets = Some((panel, subscription));
        cx.notify();
    }

    fn close_presets(&mut self, cx: &mut Context<Self>) {
        if self.presets.take().is_some() {
            cx.notify();
        }
    }

    fn make_unique(&mut self, cx: &mut Context<Self>) {
        if self.preview.clashes == 0 {
            return;
        }
        let mut rules = self.rules.clone();
        rules.add_make_unique();
        self.editor
            .update(cx, |editor, cx| editor.replace_rules(&rules, cx));
    }

    // Rendering

    fn render_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        div().size_full().p_4().child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_5()
                .rounded(RADIUS)
                .bg(p.surface)
                .border_1()
                .border_dashed()
                .border_color(p.rule)
                .child(
                    svg()
                        .path(theme::icon("folder"))
                        .size(px(40.))
                        .text_color(p.muted),
                )
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(i18n::t(cx, Key::EmptySentence)),
                )
                .child(
                    Button::new("open-empty")
                        .primary()
                        .label(i18n::t(cx, Key::Open))
                        .tooltip_with_action(i18n::t(cx, Key::TipOpen), &Open, None)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_panel(cx))),
                ),
        )
    }

    fn pane(&self, cx: &App) -> gpui::Div {
        let p = theme::tokens(cx).p;
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(p.surface)
            .border_1()
            .border_color(p.hairline)
            .rounded(RADIUS)
            .overflow_hidden()
    }

    fn render_rules(&self, cx: &mut Context<Self>) -> impl IntoElement {
        self.pane(cx)
            .w(RULES_WIDTH)
            .flex_none()
            .child(self.editor.clone())
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let (by, descending) = self.batch.sort();
        let sort_menu = Button::new("sort")
            .ghost()
            .icon(Icon::empty().path(theme::icon("sort")))
            .tooltip(language.text(Key::TipSort))
            .dropdown_menu(move |menu, _, _| {
                menu.menu_with_check(
                    language.text(Key::SortByName),
                    by == SortBy::Name,
                    Box::new(SortByName),
                )
                .menu_with_check(
                    language.text(Key::SortByModified),
                    by == SortBy::Modified,
                    Box::new(SortByModified),
                )
                .menu_with_check(
                    language.text(Key::SortBySize),
                    by == SortBy::Size,
                    Box::new(SortBySize),
                )
                .menu_with_check(
                    language.text(Key::SortByKind),
                    by == SortBy::Kind,
                    Box::new(SortByKind),
                )
                .separator()
                .menu_with_check(
                    language.text(Key::SortReverse),
                    descending,
                    Box::new(ReverseSort),
                )
            });
        let kinds = self.filter_bar.read(cx).kinds().to_vec();
        let filter_menu = Button::new("filter")
            .ghost()
            .icon(Icon::empty().path(theme::icon("filter")))
            .selected(!self.filter_bar.read(cx).is_empty())
            .tooltip(language.text(Key::TipFilter))
            .dropdown_menu(move |menu, _, _| {
                filters::KINDS
                    .iter()
                    .fold(menu, |menu, (kind, key)| {
                        menu.menu_with_check(
                            language.text(*key),
                            kinds.contains(kind),
                            filters::kind_action(*kind),
                        )
                    })
                    .separator()
                    .menu(
                        language.text(Key::FilterAddSize),
                        Box::new(filters::AddSize),
                    )
                    .menu(
                        language.text(Key::FilterAddPattern),
                        Box::new(filters::AddPattern),
                    )
                    .menu(
                        language.text(Key::FilterAddTaken),
                        Box::new(filters::AddTaken),
                    )
            });
        let import = self.settings.import;
        let import_menu = Button::new("import-options")
            .ghost()
            .icon(Icon::empty().path(theme::icon("folder")))
            .tooltip(language.text(Key::TipImportOptions))
            .dropdown_menu(move |menu, _, _| {
                menu.menu_with_check(
                    language.text(Key::ImportSubfolders),
                    import.subfolders,
                    Box::new(ToggleSubfolders),
                )
                .menu_with_check(
                    language.text(Key::ImportHidden),
                    import.hidden,
                    Box::new(ToggleHidden),
                )
                .menu_with_check(
                    language.text(Key::ImportFolders),
                    import.include_folders,
                    Box::new(ToggleIncludeFolders),
                )
            });
        div()
            .h(HEADER)
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(p.hairline)
            .child(
                div().w(px(260.)).min_w(px(140.)).flex_shrink(1.).child(
                    Input::new(&self.filter_input)
                        .small()
                        .cleanable(true)
                        .prefix(
                            svg()
                                .path(theme::icon("search"))
                                .size(px(14.))
                                .text_color(p.muted),
                        ),
                ),
            )
            .child(filter_menu)
            .child(div().flex_1())
            .child(sort_menu)
            .child(
                Button::new("inspector")
                    .ghost()
                    .icon(Icon::empty().path(theme::icon("sidebar")))
                    .selected(self.inspector_shown())
                    .tooltip_with_action(language.text(Key::TipInspector), &ToggleInspector, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.toggle_inspector(cx);
                    })),
            )
            .child(
                Button::new("history")
                    .ghost()
                    .icon(Icon::empty().path(theme::icon("history")))
                    .tooltip_with_action(language.text(Key::TipHistory), &OpenHistory, None)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenHistory), cx)),
            )
            .child(
                Button::new("settings")
                    .ghost()
                    .icon(Icon::empty().path(theme::icon("settings")))
                    .tooltip_with_action(language.text(Key::TipSettings), &OpenSettings, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_sheet(Sheet::Settings, window, cx);
                    })),
            )
            .child(import_menu)
            .child(
                Button::new("open")
                    .label(language.text(Key::Open))
                    .tooltip_with_action(language.text(Key::TipOpen), &Open, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_panel(cx))),
            )
    }

    fn render_apply_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::tokens(cx);
        let p = t.p;
        let language = i18n::language(cx);
        let total = self.batch.len();
        let shown = self.batch.shown().len();
        let count = if shown == total {
            language.count(Key::FilesOne, Key::FilesOther, total)
        } else {
            language.fill(
                Key::FilesFiltered,
                &[
                    ("shown", &language.number(shown as u64)),
                    ("count", &language.number(total as u64)),
                ],
            )
        };
        let (message, tone) = match &self.activity {
            Activity::Idle => (None, p.muted),
            Activity::Importing => (Some(language.text(Key::Importing).to_owned()), p.muted),
            Activity::Reading { done, total } => (
                Some(language.fill(
                    Key::ReadingMetadata,
                    &[
                        ("done", &language.number(*done)),
                        ("total", &language.number(*total)),
                    ],
                )),
                p.muted,
            ),
            Activity::Applying { done, total } => (
                Some(language.fill(
                    Key::Applying,
                    &[
                        ("done", &language.number(*done)),
                        ("total", &language.number(*total)),
                    ],
                )),
                p.muted,
            ),
            Activity::Applied(count) => (
                Some(language.count(Key::AppliedOne, Key::AppliedOther, *count as usize)),
                p.muted,
            ),
            Activity::Failed(error) => (
                Some(language.fill(Key::ApplyFailed, &[("error", error)])),
                p.danger,
            ),
            Activity::ImportErrors(count) => (
                Some(language.count(Key::ImportErrorsOne, Key::ImportErrorsOther, *count)),
                p.warning,
            ),
            Activity::Reversing(key) => (Some(language.text(*key).to_owned()), p.muted),
            Activity::Reversed { done, skipped } => match skipped.first() {
                None => (Some(done.clone()), p.muted),
                Some(first) => (
                    Some(format!(
                        "{done}. {}",
                        language.fill(
                            if skipped.len() == 1 {
                                Key::SkippedOne
                            } else {
                                Key::SkippedOther
                            },
                            &[
                                ("count", &language.number(skipped.len() as u64)),
                                ("reason", first),
                            ],
                        )
                    )),
                    p.warning,
                ),
            },
        };
        // The full text where the line truncates: every skipped file, or what the list shows
        // after a rename.
        let detail: Option<String> = match &self.activity {
            Activity::Applied(_) => Some(language.text(Key::AppliedTip).to_owned()),
            Activity::Reversed { skipped, .. } if !skipped.is_empty() => Some(skipped.join("\n")),
            Activity::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let make_unique = (self.preview.clashes > 0).then(|| {
            Button::new("make-unique")
                .label(language.text(Key::MakeUnique))
                .tooltip_with_action(language.text(Key::TipMakeUnique), &MakeUnique, None)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.make_unique(cx)))
        });
        let button = if self.preview.conflicts > 0 {
            Button::new("apply")
                .danger()
                .label(language.count(
                    Key::ConflictsOne,
                    Key::ConflictsOther,
                    self.preview.conflicts,
                ))
                .tooltip_with_action(language.text(Key::TipNextConflict), &NextConflict, None)
        } else if self.preview.renamed > 0 {
            Button::new("apply")
                .primary()
                .label(language.count(
                    Key::ApplyRenameOne,
                    Key::ApplyRenameOther,
                    self.preview.renamed,
                ))
                .tooltip_with_action(language.text(Key::TipApply), &Apply, None)
        } else {
            Button::new("apply")
                .label(language.text(Key::ApplyNothing))
                .disabled(true)
        };
        let busy = self.applying.is_some() || self.reversing.is_some();
        div()
            .h(APPLY_BAR)
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .border_t_1()
            .border_color(p.hairline)
            .text_size(TEXT_SM)
            .child(
                div()
                    .flex_none()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .child(count),
            )
            .child(
                div()
                    .id("activity")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(tone)
                    .children(message)
                    .when_some(detail, |line, detail| {
                        line.tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(detail.clone()).build(window, cx)
                        })
                    }),
            )
            .children(make_unique)
            .child(
                button
                    .loading(busy)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.apply(cx))),
            )
    }
}

fn accent_action(id: AccentId) -> Box<dyn gpui::Action> {
    match id {
        AccentId::Lagoon => Box::new(AccentLagoon),
        AccentId::Iris => Box::new(AccentIris),
        AccentId::Flamingo => Box::new(AccentFlamingo),
        AccentId::Lime => Box::new(AccentLime),
        AccentId::Tangerine => Box::new(AccentTangerine),
        AccentId::Cobalt => Box::new(AccentCobalt),
    }
}

/// Waits for `work` or `tick`, whichever comes first: `Some` with the result of `work`, or
/// `None` when the tick came first.
async fn futures_lite_select<T>(
    work: &mut std::pin::Pin<&mut impl std::future::Future<Output = T>>,
    tick: impl std::future::Future<Output = ()>,
) -> Option<T> {
    let mut tick = std::pin::pin!(tick);
    std::future::poll_fn(|cx| {
        if let std::task::Poll::Ready(value) = work.as_mut().poll(cx) {
            return std::task::Poll::Ready(Some(value));
        }
        tick.as_mut().poll(cx).map(|()| None)
    })
    .await
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(focus) = self.pending_focus.take() {
            window.focus(&focus, cx);
        }
        let t = theme::tokens(cx);
        let p = t.p;
        let typed = self.typed.take();
        let preview_time = self.preview_time;
        let rows = self.batch.shown().len();
        // The keystroke's frame from render to paint, beside the wait for the display.
        let render_started = Instant::now();
        let timing = canvas(
            |_, _, _| {},
            move |_, _, _, _| {
                crate::first_frame("main");
                if let Some((at, compose)) = typed
                    && crate::timing_enabled()
                {
                    eprintln!(
                        "timing: keystroke rows={rows} preview_ms={:.2} compose_ms={:.2} shown_ms={:.2} frame_ms={:.2}",
                        preview_time.as_secs_f64() * 1e3,
                        compose.as_secs_f64() * 1e3,
                        at.elapsed().as_secs_f64() * 1e3,
                        render_started.elapsed().as_secs_f64() * 1e3,
                    );
                }
            },
        )
        .absolute()
        .size_0();

        self.narrow = window.viewport_size().width < DOCK_INSPECTOR;
        let content = if self.batch.is_empty() && self.import.is_none() {
            self.render_empty(cx).into_any_element()
        } else {
            div()
                .relative()
                .size_full()
                .p_2()
                .flex()
                .gap_2()
                .child(self.render_rules(cx))
                .child(
                    self.pane(cx)
                        .flex_1()
                        .min_w_0()
                        .child(self.render_toolbar(cx))
                        .when(!self.filter_bar.read(cx).is_empty(), |pane| {
                            pane.child(self.filter_bar.clone())
                        })
                        .child(div().flex_1().min_h_0().child(self.files.clone()))
                        .child(self.render_apply_bar(cx)),
                )
                .when(!self.narrow && self.inspector_open, |row| {
                    row.child(
                        self.pane(cx)
                            .w(INSPECTOR_WIDTH)
                            .flex_none()
                            .child(self.inspector.clone()),
                    )
                })
                .when(self.narrow && self.inspector_float, |row| {
                    row.child(
                        self.pane(cx)
                            .absolute()
                            .top_2()
                            .right_2()
                            .bottom_2()
                            .w(INSPECTOR_WIDTH)
                            .bg(p.overlay)
                            .shadow_lg()
                            .child(self.inspector.clone()),
                    )
                })
                .into_any_element()
        };
        let sheet = self.render_sheet(cx);
        let presets = self.presets.as_ref().map(|(panel, _)| {
            // A backdrop closes the popover on a click anywhere else, as a menu does.
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.close_presets(cx);
                        window.focus(&this.focus, cx);
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(8.) + HEADER + px(4.))
                        .left(px(16.))
                        .w(RULES_WIDTH - px(16.))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(panel.clone()),
                )
        });
        let accent = t.accent;
        div()
            .id("workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Open, _, cx| this.open_panel(cx)))
            .on_action(cx.listener(|this, _: &Apply, _, cx| this.apply(cx)))
            .on_action(cx.listener(|this, _: &NextConflict, _, cx| this.next_conflict(cx)))
            .on_action(cx.listener(|this, _: &editor::AddRule, window, cx| {
                if !this.batch.is_empty() || this.import.is_some() {
                    this.editor
                        .update(cx, |editor, cx| editor.open_palette(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &editor::Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &editor::Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &TogglePresets, window, cx| {
                this.toggle_presets(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHistory, window, cx| {
                this.open_history(window, cx);
            }))
            .on_action(cx.listener(|this, _: &MakeUnique, _, cx| this.make_unique(cx)))
            .on_action(cx.listener(|this, _: &RecoverRollback, _, cx| {
                this.recover(namechanger_fs::Recovery::Rollback, cx);
            }))
            .on_action(cx.listener(|this, _: &RecoverFinish, _, cx| {
                this.recover(namechanger_fs::Recovery::Finish, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSubfolders, window, cx| {
                this.change_settings(|s| s.import.subfolders = !s.import.subfolders, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleHidden, window, cx| {
                this.change_settings(|s| s.import.hidden = !s.import.hidden, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleIncludeFolders, window, cx| {
                this.change_settings(
                    |s| s.import.include_folders = !s.import.include_folders,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|this, _: &filters::AddSize, window, cx| {
                this.filter_action(|bar, window, cx| bar.add_size(window, cx), window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::AddPattern, window, cx| {
                this.filter_action(|bar, window, cx| bar.add_pattern(window, cx), window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::AddTaken, window, cx| {
                this.filter_action(|bar, window, cx| bar.add_taken(window, cx), window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::ClearFilters, window, cx| {
                this.filter_action(|bar, _, cx| bar.clear(cx), window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindImages, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Image, window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindAudio, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Audio, window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindVideo, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Video, window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindDocuments, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Document, window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindFolders, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Folder, window, cx);
            }))
            .on_action(cx.listener(|this, _: &filters::KindOther, window, cx| {
                this.toggle_kind(namechanger_fs::Kind::Other, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusFilter, window, cx| {
                if !this.batch.is_empty() {
                    this.filter_input
                        .update(cx, |input, cx| input.focus(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_sheet(Sheet::Settings, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleInspector, _, cx| {
                this.toggle_inspector(cx);
            }))
            .on_action(cx.listener(|this, _: &SortByName, _, cx| this.pick_sort(SortBy::Name, cx)))
            .on_action(
                cx.listener(|this, _: &SortByModified, _, cx| this.pick_sort(SortBy::Modified, cx)),
            )
            .on_action(cx.listener(|this, _: &SortBySize, _, cx| this.pick_sort(SortBy::Size, cx)))
            .on_action(cx.listener(|this, _: &SortByKind, _, cx| this.pick_sort(SortBy::Kind, cx)))
            .on_action(cx.listener(|this, _: &ReverseSort, _, cx| {
                let (by, descending) = this.batch.sort();
                this.batch.set_sort(by, !descending);
                this.batch_changed(cx);
            }))
            .on_action(cx.listener(|this, _: &ThemeSystem, window, cx| {
                this.change_settings(|s| s.theme = ThemeChoice::System, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ThemeDark, window, cx| {
                this.change_settings(|s| s.theme = ThemeChoice::Dark, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ThemeLight, window, cx| {
                this.change_settings(|s| s.theme = ThemeChoice::Light, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LanguageSystem, window, cx| {
                this.change_settings(|s| s.language = LanguageChoice::System, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LanguageEnglish, window, cx| {
                this.change_settings(|s| s.language = LanguageChoice::En, window, cx);
            }))
            .on_action(cx.listener(|this, _: &LanguageGerman, window, cx| {
                this.change_settings(|s| s.language = LanguageChoice::De, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentLagoon, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Lagoon, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentIris, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Iris, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentFlamingo, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Flamingo, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentLime, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Lime, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentTangerine, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Tangerine, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AccentCobalt, window, cx| {
                this.change_settings(|s| s.accent = AccentId::Cobalt, window, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.import(paths.paths().to_vec(), cx);
            }))
            .relative()
            .size_full()
            .bg(p.frame)
            .text_color(p.text)
            .text_size(TEXT_BASE)
            .font_family(theme::SANS)
            .child(content)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(RADIUS)
                    .border_2()
                    .border_color(gpui::Rgba { a: 0., ..accent })
                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                        style.border_color(accent).bg(t.accent_tint)
                    }),
            )
            .children(presets)
            .children(sheet)
            .child(timing)
    }
}

impl Workspace {
    /// What the control socket's `state` request reports.
    pub fn control_state(&self, cx: &App) -> serde_json::Value {
        let editor = self.editor.read(cx);
        let rules = Preset {
            name: String::new(),
            rules: self.rules.clone(),
        }
        .to_toml();
        let names: Vec<&str> = self.preview.rows.iter().map(RowResult::name).collect();
        let paths: Vec<String> = self
            .batch
            .shown()
            .iter()
            .map(|item| item.path.display().to_string())
            .collect();
        let errors: Vec<String> = Composer::new(&self.rules)
            .errors()
            .iter()
            .map(|error| format!("{:?}: {:?}", error.at, error.kind))
            .collect();
        serde_json::json!({
            "rules": rules,
            "names": names,
            "paths": paths,
            "selected": self.files.read(cx).selected(),
            "errors": errors,
            "rows": editor.control_rows(),
            "filters": self.filter_bar.read(cx).control_chips(cx),
            "presets": self.presets.as_ref().map(|(panel, _)| panel.read(cx).control_rows()),
            "activity": format!("{:?}", self.activity),
            "sheet": self.sheet.as_ref().map(|(sheet, _)| match sheet {
                Sheet::Settings => "settings",
                Sheet::History(_) => "history",
                Sheet::Recovery(_) => "recovery",
            }),
            "can_undo": editor.next_undo().map(|entry| format!("{entry:?}")),
            "can_redo": editor.next_redo().map(|entry| format!("{entry:?}")),
        })
    }

    fn inspector_shown(&self) -> bool {
        if self.narrow {
            self.inspector_float
        } else {
            self.inspector_open
        }
    }

    fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        if self.narrow {
            self.inspector_float = !self.inspector_float;
        } else {
            self.inspector_open = !self.inspector_open;
        }
        cx.notify();
    }

    fn toggle_kind(
        &mut self,
        kind: namechanger_fs::Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.filter_action(|bar, _, cx| bar.toggle_kind(kind, cx), window, cx);
    }

    fn pick_sort(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let (_, descending) = self.batch.sort();
        self.batch.set_sort(by, descending);
        self.batch_changed(cx);
    }
}

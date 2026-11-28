//! The rule editor: the Rules pane. Rows read like the name, parts top to bottom with their
//! changes nested under them, the Whole name section, and the Extension last.
//!
//! Mouse: drag a row to move it, drag a change onto another part to nest it there, drag it
//! left to lift it to Whole name, double-click to edit. Keyboard (one tab stop): up and down
//! select, alt-up and alt-down move, alt-right nests under the part above, alt-left lifts,
//! Enter edits, Escape closes the editor, Space turns a row on or off, Delete removes it and
//! `⌘D` duplicates it. `⌘K` adds a rule at the selection by search.
//!
//! The editor owns the list and its undo stack and tells the window with
//! [`EditorEvent::Changed`]; the window composes and hands back what the rows show: the
//! errors, the selected file and the batch's names.

pub mod catalog;
mod form;
mod history;
pub mod model;
mod pick;
pub mod summary;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, Context, DispatchPhase, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollHandle, SharedString, Subscription, Window, actions, canvas, div, point,
    prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable, Icon, Sizable};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::rules::Edge;
use namechanger_core::{
    ChangeKind, Composer, Context as ComposeContext, Extractor, Field, Item, PartKind, RuleError,
    RuleErrorKind, RuleList, Scan,
};
use namechanger_meta::Meta;

use crate::i18n::{self, Key, Language};
use crate::rule_rows::{DRAG_THRESHOLD, Drag, GHOST, Press, SLIDE, Slides, slot_point};
use crate::theme::{self, HEADER, ICON_SM, RADIUS, RULE_INDENT, RULE_ROW, TEXT_BASE, TEXT_SM};
use catalog::Offer;
pub use history::UndoEntry;
use history::{EditKey, History};
use model::{Line, Role, RowId, Rules, WHOLE};

actions!(
    rule_editor,
    [
        SelectPrevious,
        SelectNext,
        MoveUp,
        MoveDown,
        Nest,
        Lift,
        Expand,
        Collapse,
        ToggleRow,
        DeleteRow,
        DuplicateRow,
        AddRule,
        Undo,
        Redo,
    ]
);

const ROWS: &str = "RuleRows";
const EDITOR: &str = "RuleEditor";

/// The gap between two rows, inside [`RULE_ROW`].
const GAP: Pixels = px(4.);
/// The most results the add-rule search shows at once.
const OFFERS: usize = 8;

/// Binds the editor's keys. Call once per app run.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(ROWS)),
        KeyBinding::new("down", SelectNext, Some(ROWS)),
        KeyBinding::new("alt-up", MoveUp, Some(ROWS)),
        KeyBinding::new("alt-down", MoveDown, Some(ROWS)),
        KeyBinding::new("alt-right", Nest, Some(ROWS)),
        KeyBinding::new("alt-left", Lift, Some(ROWS)),
        KeyBinding::new("enter", Expand, Some(ROWS)),
        KeyBinding::new("space", ToggleRow, Some(ROWS)),
        KeyBinding::new("backspace", DeleteRow, Some(ROWS)),
        KeyBinding::new("delete", DeleteRow, Some(ROWS)),
        KeyBinding::new("cmd-d", DuplicateRow, Some(ROWS)),
        KeyBinding::new("escape", Collapse, Some(EDITOR)),
        KeyBinding::new("cmd-k", AddRule, None),
        KeyBinding::new("cmd-z", Undo, None),
        KeyBinding::new("cmd-shift-z", Redo, None),
    ]);
    pick::bind_keys(cx);
}

pub enum EditorEvent {
    /// The rule list changed; compose again.
    Changed,
    /// Another row opened or closed, so what the file list highlights may change.
    Expanded,
}

/// What the window tells the editor about the files.
#[derive(Clone, Default)]
pub struct Files {
    /// The original stem of every shown file, in list order.
    pub stems: Arc<[String]>,
    /// The selected file and its place in `stems`.
    pub selected: Option<(Item, usize)>,
}

/// The add-rule search while it is open.
struct Palette {
    input: Entity<InputState>,
    offers: Vec<Offer>,
    chosen: usize,
    _subscription: Subscription,
}

/// The text fields of the open editor, by parameter key, and their subscriptions.
#[derive(Default)]
struct Form {
    row: Option<RowId>,
    inputs: Vec<(&'static str, Entity<InputState>)>,
    subscriptions: Vec<Subscription>,
    /// Focus the first field on the next render, after the editor opened.
    focus_first: bool,
}

pub struct RuleEditor {
    rules: Rules,
    history: History,
    selected: RowId,
    expanded: Option<RowId>,
    /// The errors of the last compose, by row; `None` is the list as a whole.
    errors: Vec<(Option<RowId>, RuleErrorKind)>,
    files: Files,
    /// The open row's result for the selected file, from [`RuleEditor::refresh_sample`].
    sample: Option<String>,
    /// The last Reformat Date scan and the row it was run for.
    scan: Option<(RowId, Scan)>,
    /// Checksums read so far while a list with a Hash part composes.
    hashing: Option<(u64, u64)>,
    /// Names the open Smart Extract row finds something in, and how many names there are.
    matches: Option<(usize, usize)>,
    meta: Arc<Meta>,
    context: ComposeContext,
    form: Form,
    palette: Option<Palette>,
    pick: pick::Pick,
    slides: Slides,
    press: Option<Press>,
    drag: Option<Drag>,
    /// The list's top-left corner in the window, from the last paint.
    origin: Rc<Cell<Point<Pixels>>>,
    /// The open row's editor height, measured at the last paint.
    body: Rc<Cell<Pixels>>,
    /// Where a date format field was at the last paint, so its token reference opens under
    /// it at its width and fits the window.
    field: Rc<Cell<Bounds<Pixels>>>,
    /// Rows whose summary was cut off at the last paint; they show it in full in a tooltip.
    truncated: Rc<RefCell<HashSet<RowId>>>,
    /// Scroll the open row into view once its editor has been measured.
    reveal: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<EditorEvent> for RuleEditor {}

impl Focusable for RuleEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl RuleEditor {
    pub fn new(rules: &RuleList, meta: Arc<Meta>, cx: &mut Context<Self>) -> Self {
        let rules = Rules::from_list(rules);
        let selected = rules.lines().first().map_or(WHOLE, |line| line.id);
        Self {
            rules,
            history: History::default(),
            selected,
            expanded: None,
            errors: Vec::new(),
            files: Files::default(),
            sample: None,
            scan: None,
            hashing: None,
            matches: None,
            meta,
            context: ComposeContext::new(Timestamp::now(), TimeZone::system()),
            form: Form::default(),
            palette: None,
            pick: pick::Pick::new(cx),
            slides: Slides::default(),
            press: None,
            drag: None,
            origin: Rc::default(),
            body: Rc::default(),
            field: Rc::default(),
            truncated: Rc::default(),
            reveal: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// The list to compose.
    pub fn rule_list(&self) -> RuleList {
        self.rules.to_list()
    }

    /// The errors of the last compose, as rows show them.
    pub fn set_errors(&mut self, errors: &[RuleError], cx: &mut Context<Self>) {
        let errors: Vec<_> = errors
            .iter()
            .map(|error| (self.rules.id_at(error.at), error.kind.clone()))
            .collect();
        if errors != self.errors {
            self.errors = errors;
            cx.notify();
        }
    }

    /// The double extensions the samples split names by, from the settings.
    pub fn set_extensions(&mut self, extensions: namechanger_core::Extensions) {
        self.context.extensions = extensions;
    }

    pub fn set_files(&mut self, files: Files, cx: &mut Context<Self>) {
        let selection_moved = files.selected.as_ref().map(|(item, _)| &item.path)
            != self.files.selected.as_ref().map(|(item, _)| &item.path);
        self.files = files;
        if selection_moved {
            self.pick.reset();
        }
        self.refresh_sample(cx);
        cx.notify();
    }

    pub fn set_hashing(&mut self, hashing: Option<(u64, u64)>, cx: &mut Context<Self>) {
        if hashing != self.hashing {
            self.hashing = hashing;
            cx.notify();
        }
    }

    pub fn set_matches(&mut self, matches: Option<(usize, usize)>, cx: &mut Context<Self>) {
        if matches != self.matches {
            self.matches = matches;
            cx.notify();
        }
    }

    /// The pattern of the open Smart Extract row, for highlighting its matches in the list.
    pub fn highlight(&self) -> Option<(Extractor, Edge)> {
        let id = self.expanded?;
        let PartKind::SmartExtract(smart) = &self.rules.part(id)?.kind else {
            return None;
        };
        let extractor = match smart.regex.as_deref() {
            Some(regex) if smart.pattern == namechanger_core::rules::SmartPattern::Custom => {
                Extractor::custom(regex).ok()?
            }
            _ => Extractor::builtin(smart.pattern)?,
        };
        Some((extractor, smart.occurrence))
    }

    /// The rows in display order as `depth summary` lines, with `*` on the selected row and
    /// `+` on the open one, for the control socket.
    pub fn control_rows(&self) -> Vec<String> {
        let language = Language::En;
        self.rules
            .lines()
            .iter()
            .map(|line| {
                let mark = match (line.id == self.selected, self.expanded == Some(line.id)) {
                    (_, true) => "+",
                    (true, false) => "*",
                    _ => " ",
                };
                let off = if self.rules.enabled(line.id) {
                    ""
                } else {
                    " (off)"
                };
                format!(
                    "{mark}{}{}{off}",
                    "  ".repeat(line.depth.into()),
                    self.summary(line, language)
                )
            })
            .collect()
    }

    /// The language changed; words in the open form follow on the next render.
    pub fn relocalize(&mut self, cx: &mut Context<Self>) {
        self.clear_form();
        self.refresh_sample(cx);
        cx.notify();
    }

    fn language(&self, cx: &App) -> Language {
        i18n::language(cx)
    }

    // Edits

    /// Applies `edit` to the list, records the step and tells the window. `key` joins a run of
    /// keystrokes in one field into one undo step.
    fn edit(
        &mut self,
        key: Option<EditKey>,
        edit: impl FnOnce(&mut Rules) -> bool,
        cx: &mut Context<Self>,
    ) {
        let before = self.rules.clone();
        if !edit(&mut self.rules) {
            return;
        }
        self.history.record(&before, key);
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.rules.find(self.selected).is_none() {
            self.selected = self.rules.lines().first().map_or(WHOLE, |line| line.id);
        }
        if self
            .expanded
            .is_some_and(|id| self.rules.find(id).is_none())
        {
            self.collapse_quietly();
        }
        self.refresh_sample(cx);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// Undoes the newest rule edit. A rename on top is the window's to reverse, see
    /// [`RuleEditor::next_undo`].
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(rules) = self.history.undo(&self.rules) {
            self.restore(rules, cx);
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(rules) = self.history.redo(&self.rules) {
            self.restore(rules, cx);
        }
    }

    pub fn next_undo(&self) -> Option<UndoEntry> {
        self.history.next_undo().cloned()
    }

    pub fn next_redo(&self) -> Option<UndoEntry> {
        self.history.next_redo().cloned()
    }

    /// Puts a rename on the undo stack, by journal entry id.
    pub fn record_rename(&mut self, id: String, cx: &mut Context<Self>) {
        self.history.record_rename(id);
        cx.notify();
    }

    /// The newest rename was undone on disk as entry `undo`, with the rules it was made with.
    pub fn renamed_back(&mut self, undo: String, rules: Option<RuleList>, cx: &mut Context<Self>) {
        self.history.renamed_back(undo);
        self.restore_list(rules, cx);
    }

    /// The newest undone rename ran again as entry `redo`, with the rules it was made with.
    pub fn renamed_again(&mut self, redo: String, rules: Option<RuleList>, cx: &mut Context<Self>) {
        self.history.renamed_again(redo);
        self.restore_list(rules, cx);
    }

    /// A journal entry was reversed outside the undo stack; `⌘Z` no longer offers it.
    pub fn forget_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        self.history.forget_rename(id);
        cx.notify();
    }

    /// Replaces the whole list as one undoable edit: a preset applied, the rules of an undone
    /// rename, Make unique from the Apply bar.
    pub fn replace_rules(&mut self, list: &RuleList, cx: &mut Context<Self>) {
        let rules = Rules::from_list(list);
        if rules.to_list() == self.rules.to_list() {
            return;
        }
        self.history.record(&self.rules, None);
        self.restore(rules, cx);
    }

    fn restore_list(&mut self, rules: Option<RuleList>, cx: &mut Context<Self>) {
        match rules {
            Some(list) if list != self.rules.to_list() => self.restore(Rules::from_list(&list), cx),
            _ => cx.notify(),
        }
    }

    fn restore(&mut self, rules: Rules, cx: &mut Context<Self>) {
        self.rules = rules;
        // The fields reload their values from the restored list.
        self.clear_form();
        self.changed(cx);
    }

    fn select_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let lines = self.rules.lines();
        let at = lines
            .iter()
            .position(|line| line.id == self.selected)
            .unwrap_or(0);
        let to = at.saturating_add_signed(delta).min(lines.len() - 1);
        self.selected = lines[to].id;
        cx.notify();
    }

    fn move_selected(&mut self, up: bool, cx: &mut Context<Self>) {
        let id = self.selected;
        self.edit(None, |rules| rules.move_by(id, up), cx);
    }

    fn nest_selected(&mut self, cx: &mut Context<Self>) {
        let id = self.selected;
        self.edit(None, |rules| rules.nest(id), cx);
    }

    fn lift_selected(&mut self, cx: &mut Context<Self>) {
        let id = self.selected;
        self.edit(None, |rules| rules.lift(id), cx);
    }

    fn toggle_row(&mut self, id: RowId, cx: &mut Context<Self>) {
        self.edit(None, |rules| rules.toggle(id), cx);
    }

    fn delete_row(&mut self, id: RowId, cx: &mut Context<Self>) {
        let mut next = None;
        self.edit(
            None,
            |rules| {
                next = rules.remove(id);
                next.is_some()
            },
            cx,
        );
        if let Some(next) = next {
            self.selected = next;
        }
    }

    fn duplicate_row(&mut self, id: RowId, cx: &mut Context<Self>) {
        let mut copy = None;
        self.edit(
            None,
            |rules| {
                copy = rules.duplicate(id);
                copy.is_some()
            },
            cx,
        );
        if let Some(copy) = copy {
            self.selected = copy;
        }
    }

    /// Adds what the search offered at the selection and opens its editor.
    fn add(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let selected = Some(self.selected);
        let mut added = WHOLE;
        self.edit(
            None,
            |rules| {
                added = match offer {
                    Offer::Part(kind) => rules.insert_part(kind.new_part(), selected),
                    Offer::Field(field) => {
                        rules.insert_part(catalog::part_for_field(field), selected)
                    }
                    Offer::Change(kind) => rules.insert_change(kind.new_change(), selected),
                };
                true
            },
            cx,
        );
        self.selected = added;
        if matches!(
            self.rules.change(added).map(|c| &c.kind),
            Some(ChangeKind::Date(_))
        ) {
            self.run_scan(added, cx);
        }
        self.expand(added, window, cx);
    }

    /// Adds a metadata field as a part at the selection, from the inspector's "+".
    pub fn add_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.add(Offer::Field(field), window, cx);
    }

    // Opening and closing a row's editor

    fn expand(&mut self, id: RowId, window: &mut Window, cx: &mut Context<Self>) {
        if self.rules.role(id) == Some(Role::Header) {
            return;
        }
        self.selected = id;
        if self.expanded != Some(id) {
            self.clear_form();
            self.expanded = Some(id);
            self.body.set(Pixels::ZERO);
            self.pick.reset();
            cx.emit(EditorEvent::Expanded);
        }
        self.form.focus_first = true;
        self.reveal = true;
        self.history.break_run();
        self.refresh_sample(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn collapse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
            return;
        }
        if self.expanded.is_some() {
            self.collapse_quietly();
            cx.emit(EditorEvent::Expanded);
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn collapse_quietly(&mut self) {
        self.expanded = None;
        self.clear_form();
        self.history.break_run();
    }

    fn clear_form(&mut self) {
        self.form = Form::default();
    }

    /// The open row's result for the selected file, or the first shown file.
    fn refresh_sample(&mut self, cx: &App) {
        self.sample = None;
        let Some(id) = self.expanded else {
            return;
        };
        let Some((item, _)) = self.files.selected.as_ref() else {
            return;
        };
        let Some(list) = self.rules.sample(id) else {
            return;
        };
        self.context.locale = self.language(cx).locale();
        self.context.now = Timestamp::now();
        let composer = Composer::new(&list);
        if !composer.errors().is_empty() {
            return;
        }
        let rows = composer.compose(std::slice::from_ref(item), &*self.meta, &self.context);
        self.sample = rows.first().map(|row| row.name().to_owned());
    }

    // The Reformat Date scan

    /// Scans the shown names for dates; the row lists what it found to pick from.
    fn run_scan(&mut self, id: RowId, cx: &mut Context<Self>) {
        let scan = namechanger_core::scan(self.files.stems.iter().map(String::as_str));
        self.scan = Some((id, scan));
        cx.notify();
    }

    // The add-rule search

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(palette) = &self.palette {
            palette
                .input
                .update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let language = self.language(cx);
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(language.text(Key::AddPlaceholder)));
        let subscription =
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        let query = input.read(cx).value().to_string();
                        let language = this.language(cx);
                        if let Some(palette) = this.palette.as_mut() {
                            palette.offers = catalog::search(&query, language);
                            palette.chosen = 0;
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.confirm_palette(window, cx),
                    InputEvent::Blur => this.close_palette(window, cx),
                    InputEvent::Focus => {}
                },
            );
        input.update(cx, |input, cx| input.focus(window, cx));
        self.palette = Some(Palette {
            input,
            offers: catalog::search("", language),
            chosen: 0,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn step_palette(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(palette) = self.palette.as_mut() {
            let last = palette.offers.len().saturating_sub(1);
            palette.chosen = palette.chosen.saturating_add_signed(delta).min(last);
            cx.notify();
        }
    }

    fn confirm_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = self.palette.take() else {
            return;
        };
        if let Some(offer) = palette.offers.get(palette.chosen).copied() {
            self.add(offer, window, cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    // Dragging

    fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let pointer = position - self.origin.get();
        if let Some(drag) = self.drag.as_mut() {
            drag.move_to(pointer);
            cx.notify();
        } else if let Some(press) = &self.press {
            let moved = pointer - press.at;
            if moved.x.abs().max(moved.y.abs()) > DRAG_THRESHOLD {
                let lines = self.rules.lines();
                if let Some(mut drag) = Drag::new(&lines, press.index, press.at, press.row) {
                    // A drag arranges collapsed rows; the open editor closes first.
                    if self.expanded.is_some() {
                        self.collapse_quietly();
                        cx.emit(EditorEvent::Expanded);
                    }
                    drag.move_to(pointer);
                    self.drag = Some(drag);
                }
                self.press = None;
                cx.notify();
            }
        }
    }

    fn released(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        if let Some(drag) = self.drag.take() {
            let order: Vec<RowId> = drag.arrangement().iter().map(|line| line.id).collect();
            if let Some(head) = drag.block().first() {
                self.selected = head.id;
            }
            self.edit(None, |rules| rules.arrange(&order), cx);
        }
        cx.notify();
    }

    /// Where every row is laid out now, and how tall the list is.
    fn layout(&self, lines: &[Line]) -> (Vec<(RowId, Point<Pixels>)>, Pixels) {
        if let Some(drag) = &self.drag {
            let mut places: Vec<(RowId, Point<Pixels>)> = drag
                .arrangement()
                .iter()
                .enumerate()
                .filter(|(_, line)| !drag.is_dragged(line.id))
                .map(|(index, line)| (line.id, slot_point(index, line.depth)))
                .collect();
            places.push((GHOST, drag.ghost()));
            return (places, RULE_ROW * lines.len() as f32);
        }
        let mut y = Pixels::ZERO;
        let mut places = Vec::with_capacity(lines.len());
        for line in lines {
            places.push((line.id, point(RULE_INDENT * f32::from(line.depth), y)));
            y += RULE_ROW;
            if self.expanded == Some(line.id) {
                y += self.body.get();
            }
        }
        (places, y)
    }

    // Rendering

    fn error_for(&self, id: RowId) -> Option<&RuleErrorKind> {
        self.errors
            .iter()
            .find(|(at, _)| *at == Some(id))
            .map(|(_, kind)| kind)
    }

    fn error_text(&self, kind: &RuleErrorKind, language: Language) -> String {
        match kind {
            RuleErrorKind::InvalidRegex(message) => message.clone(),
            RuleErrorKind::Missing(param) => language.fill(
                Key::ErrorMissing,
                &[("field", language.text(form::param_label(param)))],
            ),
            RuleErrorKind::ZeroLevel => language.text(Key::ErrorZeroLevel).to_owned(),
            RuleErrorKind::MakeUniqueInPart => language.text(Key::ErrorMakeUniqueInPart).to_owned(),
            RuleErrorKind::EmptyStem => language.text(Key::ErrorEmptyStem).to_owned(),
        }
    }

    fn summary(&self, line: &Line, language: Language) -> String {
        match line.role {
            Role::Header => language.text(Key::WholeName).to_owned(),
            _ if line.role.is_change() => self
                .rules
                .change(line.id)
                .map(|change| summary::change(&change.kind, language))
                .unwrap_or_default(),
            _ => {
                let Some(part) = self.rules.part(line.id) else {
                    return String::new();
                };
                if let (PartKind::Hash(_), Some((done, total))) = (&part.kind, self.hashing)
                    && part.enabled
                {
                    return language.fill(
                        Key::Hashing,
                        &[
                            ("done", &language.number(done)),
                            ("total", &language.number(total)),
                        ],
                    );
                }
                summary::part(&part.kind, language)
            }
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = self.language(cx);
        div()
            .h(HEADER)
            .flex_none()
            .pl_4()
            .pr_2()
            .flex()
            .items_center()
            .gap_1()
            .border_b_1()
            .border_color(p.hairline)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .child(language.text(Key::RulesTitle)),
            )
            .child(
                Button::new("presets")
                    .ghost()
                    .small()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(p.muted)
                            .child(language.text(Key::PresetsTitle))
                            .child(
                                svg()
                                    .path(theme::icon("chevron-down"))
                                    .size(px(12.))
                                    .text_color(p.muted),
                            ),
                    )
                    .tooltip_with_action(
                        language.text(Key::TipPresets),
                        &crate::presets::TogglePresets,
                        None,
                    )
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(crate::presets::TogglePresets), cx);
                    }),
            )
            .child(
                Button::new("undo-rules")
                    .ghost()
                    .small()
                    .icon(Icon::empty().path(theme::icon("undo")))
                    .disabled(!self.history.can_undo())
                    .tooltip_with_action(language.text(Key::TipUndo), &Undo, None)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Undo), cx)),
            )
            .child(
                Button::new("redo-rules")
                    .ghost()
                    .small()
                    .icon(Icon::empty().path(theme::icon("redo")))
                    .disabled(!self.history.can_redo())
                    .tooltip_with_action(language.text(Key::TipRedo), &Redo, None)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Redo), cx)),
            )
            .child(
                Button::new("add-rule")
                    .ghost()
                    .small()
                    .icon(Icon::empty().path(theme::icon("plus")))
                    .tooltip_with_action(language.text(Key::TipAddRule), &AddRule, None)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_palette(window, cx);
                    })),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &mut self,
        index: usize,
        line: Line,
        at: Point<Pixels>,
        dragged: bool,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = theme::tokens(cx);
        let p = t.p;
        let language = self.language(cx);
        let id = line.id;
        let selected = id == self.selected && self.drag.is_none();
        let ring = dragged || (focused && selected);
        let expanded = self.expanded == Some(id) && !dragged;
        let enabled = self.rules.enabled(id);
        let error = self.error_for(id).cloned();
        let header = line.role == Role::Header;
        let summary: SharedString = self.summary(&line, language).into();
        let ink = if !enabled {
            p.faint
        } else if line.role.is_change() {
            p.muted
        } else {
            p.text
        };
        let entity = cx.entity().downgrade();

        // A quiet box: an empty one marks the exception, a row that is off.
        let toggle = (!header).then(|| {
            let toggle_entity = entity.clone();
            div()
                .id(("toggle", id))
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if enabled { p.muted } else { p.rule })
                .hover(|style| style.border_color(p.text))
                .cursor_pointer()
                .tooltip({
                    let tip = language.text(Key::TipToggle);
                    move |window, cx| Tooltip::new(tip).build(window, cx)
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| {
                    let _ = toggle_entity.update(cx, |this, cx| this.toggle_row(id, cx));
                })
                .when(enabled, |box_| {
                    box_.child(
                        svg()
                            .path(theme::icon("check"))
                            .size(px(12.))
                            .text_color(p.text),
                    )
                })
        });
        let stop_press =
            |div: gpui::Div| div.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let controls = (!header).then(|| {
            let menu_entity = entity.clone();
            let can_delete = matches!(line.role, Role::Part | Role::Change | Role::MakeUnique);
            let can_duplicate = matches!(line.role, Role::Part | Role::Change);
            let nests = self.rules.find(id).is_some_and(|place| {
                matches!(place, model::Place::Whole(_)) && line.role == Role::Change
            });
            let lifts = matches!(self.rules.find(id), Some(model::Place::Change { .. }));
            let focus = self.focus.clone();
            div().flex().flex_none().items_center().gap_1().child(
                stop_press(div()).child(
                    Button::new(("row-menu", id))
                        .ghost()
                        .xsmall()
                        .icon(Icon::empty().path(theme::icon("more")))
                        .tab_stop(false)
                        .tooltip(language.text(Key::TipRowMenu))
                        .dropdown_menu(move |menu, _, _| {
                            let item = |key: Key, action: Box<dyn gpui::Action>| {
                                PopupMenuItem::new(language.text(key)).action(action)
                            };
                            let menu_entity = menu_entity.clone();
                            menu.action_context(focus.clone())
                                .item(item(Key::MenuEdit, Box::new(Expand)).on_click({
                                    let entity = menu_entity.clone();
                                    move |_, window, cx| {
                                        let _ = entity.update(cx, |this, cx| {
                                            this.expand(id, window, cx);
                                        });
                                    }
                                }))
                                .when(can_duplicate, |menu| {
                                    let entity = menu_entity.clone();
                                    menu.item(
                                        item(Key::MenuDuplicate, Box::new(DuplicateRow)).on_click(
                                            move |_, _, cx| {
                                                let _ = entity.update(cx, |this, cx| {
                                                    this.duplicate_row(id, cx);
                                                });
                                            },
                                        ),
                                    )
                                })
                                .when(nests, |menu| {
                                    let entity = menu_entity.clone();
                                    menu.item(item(Key::MenuNest, Box::new(Nest)).on_click(
                                        move |_, _, cx| {
                                            let _ = entity.update(cx, |this, cx| {
                                                this.edit(None, |r| r.nest(id), cx);
                                            });
                                        },
                                    ))
                                })
                                .when(lifts, |menu| {
                                    let entity = menu_entity.clone();
                                    menu.item(item(Key::MenuLift, Box::new(Lift)).on_click(
                                        move |_, _, cx| {
                                            let _ = entity.update(cx, |this, cx| {
                                                this.edit(None, |r| r.lift(id), cx);
                                            });
                                        },
                                    ))
                                })
                                .when(can_delete, |menu| {
                                    let entity = menu_entity.clone();
                                    menu.separator().item(
                                        item(Key::MenuDelete, Box::new(DeleteRow)).on_click(
                                            move |_, _, cx| {
                                                let _ = entity.update(cx, |this, cx| {
                                                    this.delete_row(id, cx);
                                                });
                                            },
                                        ),
                                    )
                                })
                        }),
                ),
            )
        });
        let alert = error.as_ref().map(|kind| {
            let message: SharedString = self.error_text(kind, language).into();
            div()
                .id(("row-error", id))
                .flex_none()
                .tooltip(move |window, cx| Tooltip::new(message.clone()).build(window, cx))
                .child(
                    svg()
                        .path(theme::icon("alert"))
                        .size(ICON_SM)
                        .text_color(p.danger),
                )
        });
        let hash_stop = (self.hashing.is_some()
            && enabled
            && matches!(
                self.rules.part(id).map(|p| &p.kind),
                Some(PartKind::Hash(_))
            ))
        .then(|| {
            stop_press(div()).child(
                Button::new(("stop-hash", id))
                    .ghost()
                    .xsmall()
                    .label(language.text(Key::Stop))
                    .tooltip(language.text(Key::TipStopHash))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(None, |rules| rules.set_enabled(id, false), cx);
                    })),
            )
        });

        let row_header = div()
            .h(RULE_ROW - GAP)
            .flex_none()
            .pl_3()
            .pr_1()
            .flex()
            .items_center()
            .gap_2()
            .children(toggle)
            .child(
                div()
                    .id(("summary", id))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(header, |label| {
                        label.text_size(TEXT_SM).font_weight(FontWeight::MEDIUM)
                    })
                    .text_color(if header { p.muted } else { ink })
                    .when(error.is_some() && !header, |label| {
                        label.text_color(p.danger)
                    })
                    .when(!enabled, |label| label.line_through())
                    .when(self.truncated.borrow().contains(&id), |label| {
                        let full = summary.clone();
                        label
                            .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    })
                    .child(self.measure_summary(id, summary.clone()))
                    .child(summary),
            )
            .children(alert)
            .children(hash_stop)
            .children(controls);

        let body = expanded.then(|| {
            let measured = self.body.clone();
            let form = self.render_body(id, window, cx);
            div()
                .relative()
                .border_t_1()
                .border_color(p.hairline)
                .child(
                    canvas(
                        move |bounds, window, _| {
                            if measured.get() != bounds.size.height {
                                measured.set(bounds.size.height);
                                window.refresh();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .child(form)
        });

        div()
            .id(("rule-row", id))
            .absolute()
            .left(at.x)
            .top(at.y)
            .right(px(0.) - at.x + RULE_INDENT * f32::from(line.depth))
            .when(!expanded, |row| row.h(RULE_ROW - GAP))
            .flex()
            .flex_col()
            .rounded(RADIUS)
            .text_size(TEXT_BASE)
            .when(header && !ring, |row| {
                row.when(selected, |row| row.bg(p.selected))
            })
            .when(!header || ring, |row| {
                row.border_1()
                    .border_color(if ring { t.accent } else { p.hairline })
            })
            .when(!header, |row| {
                row.bg(if dragged { p.overlay } else { p.raised })
                    .when(selected && !ring, |row| row.border_color(p.rule))
            })
            .when(dragged, |row| row.shadow_lg())
            .when(line.role.moves(), |row| row.cursor_grab())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    // Clicks inside the open editor belong to its fields.
                    if this.expanded == Some(id) {
                        let top = this.origin.get().y + at.y + RULE_ROW - GAP;
                        if event.position.y > top {
                            return;
                        }
                    }
                    window.focus(&this.focus, cx);
                    this.selected = id;
                    if event.click_count >= 2 {
                        this.expand(id, window, cx);
                        return;
                    }
                    let pointer = event.position - this.origin.get();
                    this.press = Some(Press {
                        index,
                        at: pointer,
                        row: at,
                    });
                    cx.notify();
                }),
            )
            .child(row_header)
            .children(body)
            .into_any_element()
    }

    /// Notes at paint whether the row's summary fits its line, for the tooltip on cut-off rows.
    fn measure_summary(&self, id: RowId, summary: SharedString) -> impl IntoElement + use<> {
        let truncated = self.truncated.clone();
        canvas(
            move |bounds, window, _| {
                let style = window.text_style();
                let size = style.font_size.to_pixels(window.rem_size());
                let width = window
                    .text_system()
                    .shape_line(summary.clone(), size, &[style.to_run(summary.len())], None)
                    .width;
                let cut = width > bounds.size.width + px(0.5);
                let changed = if cut {
                    truncated.borrow_mut().insert(id)
                } else {
                    truncated.borrow_mut().remove(&id)
                };
                if changed {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Scrolls the list so the open row and its editor show, once the editor is measured.
    fn reveal_expanded(&mut self, places: &[(RowId, Point<Pixels>)]) {
        let body = self.body.get();
        let Some(id) = self.expanded.filter(|_| self.reveal && body > Pixels::ZERO) else {
            return;
        };
        self.reveal = false;
        let Some(at) = places
            .iter()
            .find(|(other, _)| *other == id)
            .map(|(_, at)| at.y)
        else {
            return;
        };
        let viewport = self.scroll.bounds().size.height;
        let offset = self.scroll.offset();
        // The list sits inside the scroll area's 12 px padding.
        let pad = px(12.);
        let top = pad + at;
        let bottom = top + RULE_ROW - GAP + body + pad;
        let shown_top = -offset.y;
        let new_top = if bottom > shown_top + viewport {
            (bottom - viewport).min(top - pad)
        } else if top - pad < shown_top {
            top - pad
        } else {
            return;
        };
        self.scroll
            .set_offset(point(offset.x, -new_top.max(Pixels::ZERO)));
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let palette = self.palette.as_ref()?;
        let t = theme::tokens(cx);
        let p = t.p;
        let language = self.language(cx);
        let start = palette.chosen.saturating_sub(OFFERS - 1);
        let rows: Vec<_> = palette
            .offers
            .iter()
            .enumerate()
            .skip(start)
            .take(OFFERS)
            .map(|(index, offer)| {
                let offer = *offer;
                let chosen = index == palette.chosen;
                div()
                    .id(("offer", index))
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(px(6.))
                    .when(chosen, |row| row.bg(p.chosen))
                    .when(!chosen, |row| row.hover(|style| style.bg(p.chosen)))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if let Some(palette) = this.palette.as_mut() {
                            palette.chosen = index;
                        }
                        this.confirm_palette(window, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(p.text)
                            .child(offer.name(language)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(TEXT_SM)
                            .text_color(p.muted)
                            .child(language.text(offer.meta())),
                    )
            })
            .collect();
        let empty = palette.offers.is_empty().then(|| {
            div()
                .px_3()
                .py_2()
                .text_color(p.muted)
                .child(language.text(Key::AddNothing))
        });
        Some(
            div()
                .absolute()
                .top(HEADER + px(4.))
                .left_2()
                .right_2()
                .p_1p5()
                .flex()
                .flex_col()
                .gap_1()
                .bg(p.overlay)
                .border_1()
                .border_color(p.rule)
                .rounded(RADIUS)
                .shadow_lg()
                .occlude()
                .capture_action(
                    cx.listener(|this, _: &gpui_component::input::MoveUp, _, cx| {
                        cx.stop_propagation();
                        this.step_palette(-1, cx);
                    }),
                )
                .capture_action(
                    cx.listener(|this, _: &gpui_component::input::MoveDown, _, cx| {
                        cx.stop_propagation();
                        this.step_palette(1, cx);
                    }),
                )
                .capture_action(cx.listener(
                    |this, _: &gpui_component::input::Escape, window, cx| {
                        cx.stop_propagation();
                        this.close_palette(window, cx);
                    },
                ))
                .child(
                    Input::new(&palette.input).prefix(
                        svg()
                            .path(theme::icon("search"))
                            .size(ICON_SM)
                            .text_color(p.muted),
                    ),
                )
                .children(rows)
                .children(empty),
        )
    }

    fn render_list_error(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (_, kind) = self.errors.iter().find(|(at, _)| at.is_none())?;
        let p = theme::tokens(cx).p;
        let message = self.error_text(kind, self.language(cx));
        Some(
            div()
                .mx_3()
                .mt_3()
                .px_3()
                .py_2()
                .rounded(RADIUS)
                .border_1()
                .border_color(gpui::Rgba { a: 0.3, ..p.danger })
                .bg(gpui::Rgba {
                    a: 0.08,
                    ..p.danger
                })
                .text_size(TEXT_SM)
                .text_color(p.danger)
                .child(message),
        )
    }
}

/// A handler for a row key that runs only while the rows themselves have the keyboard, so
/// Space, Delete and the arrows keep working in the open editor's fields.
fn rows<A: gpui::Action>(
    cx: &mut Context<RuleEditor>,
    f: impl Fn(&mut RuleEditor, &A, &mut Window, &mut Context<RuleEditor>) + 'static,
) -> impl Fn(&A, &mut Window, &mut App) + 'static {
    cx.listener(move |this, action: &A, window, cx| {
        if this.focus.is_focused(window) {
            f(this, action, window, cx);
        } else {
            cx.propagate();
        }
    })
}

impl Render for RuleEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let lines = self.rules.lines();
        let (places, height) = self.layout(&lines);
        let duration = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            SLIDE
        };
        self.slides.layout(places.iter().copied(), duration);
        self.reveal_expanded(&places);
        if let Some(drag) = &self.drag {
            let head = drag.head();
            let base = drag.block()[0].depth;
            for (offset, line) in drag.block().iter().enumerate() {
                let at = head + slot_point(offset, line.depth.saturating_sub(base));
                self.slides.pin(line.id, at);
            }
        }
        if self.slides.is_moving(now) {
            window.request_animation_frame();
        }
        let focused = self.focus.contains_focused(window, cx) || self.focus.is_focused(window);
        let place = |id: RowId| {
            places
                .iter()
                .find(|(other, _)| *other == id)
                .map(|(_, at)| *at)
        };

        let accent = theme::tokens(cx).accent;
        let ghost = self.drag.as_ref().map(|drag| {
            let at = drag.ghost() + self.slides.offset(GHOST, now);
            div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .right(px(0.))
                .h(RULE_ROW * drag.block().len() as f32 - GAP)
                .rounded(RADIUS)
                .border_1()
                .border_dashed()
                .border_color(accent)
        });

        let mut children = Vec::with_capacity(lines.len());
        let mut dragged_rows = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let dragged = self
                .drag
                .as_ref()
                .is_some_and(|drag| drag.is_dragged(line.id));
            let at = if dragged {
                let drag = self.drag.as_ref().expect("checked above");
                let base = drag.block()[0].depth;
                let offset = drag
                    .block()
                    .iter()
                    .position(|other| other.id == line.id)
                    .unwrap_or(0);
                drag.head() + slot_point(offset, line.depth.saturating_sub(base))
            } else {
                let Some(at) = place(line.id) else {
                    continue;
                };
                at + self.slides.offset(line.id, now)
            };
            let row = self.render_row(index, *line, at, dragged, focused, window, cx);
            if dragged {
                dragged_rows.push(row);
            } else {
                children.push(row);
            }
        }
        // Dragged rows paint last, above the rest.
        children.extend(dragged_rows);

        let origin = self.origin.clone();
        let tracking = self.press.is_some() || self.drag.is_some();
        let entity = cx.entity();
        let tracker = canvas(
            move |bounds, _, _| origin.set(bounds.origin),
            move |_, _, window, _| {
                if !tracking {
                    return;
                }
                let moves = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moves.update(cx, |this, cx| this.pointer_moved(event.position, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        entity.update(cx, |this, cx| this.released(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let list = div()
            .key_context(ROWS)
            .track_focus(&self.focus)
            .on_action(rows(cx, |this, _: &SelectPrevious, _, cx| {
                this.select_by(-1, cx)
            }))
            .on_action(rows(cx, |this, _: &SelectNext, _, cx| {
                this.select_by(1, cx)
            }))
            .on_action(rows(cx, |this, _: &MoveUp, _, cx| {
                this.move_selected(true, cx)
            }))
            .on_action(rows(cx, |this, _: &MoveDown, _, cx| {
                this.move_selected(false, cx)
            }))
            .on_action(rows(cx, |this, _: &Nest, _, cx| this.nest_selected(cx)))
            .on_action(rows(cx, |this, _: &Lift, _, cx| this.lift_selected(cx)))
            .on_action(rows(cx, |this, _: &Expand, window, cx| {
                this.expand(this.selected, window, cx);
            }))
            .on_action(rows(cx, |this, _: &ToggleRow, _, cx| {
                this.toggle_row(this.selected, cx);
            }))
            .on_action(rows(cx, |this, _: &DeleteRow, _, cx| {
                this.delete_row(this.selected, cx);
            }))
            .on_action(rows(cx, |this, _: &DuplicateRow, _, cx| {
                this.duplicate_row(this.selected, cx);
            }))
            .relative()
            .w_full()
            .h(height)
            .child(tracker)
            .children(ghost)
            .children(children);

        let palette = self.render_palette(cx);
        let list_error = self.render_list_error(cx);
        div()
            .key_context(EDITOR)
            .on_action(cx.listener(|this, _: &Collapse, window, cx| this.collapse(window, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .children(list_error)
            .child(
                div()
                    .id("rule-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_3()
                    .child(list),
            )
            .children(palette)
    }
}

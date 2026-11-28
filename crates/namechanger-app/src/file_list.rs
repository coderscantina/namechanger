//! The file list: a virtualized list of old and new names with the changed span of each new
//! name tinted, the row's status in words, one tab stop with arrow keys inside.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, ClickEvent, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, KeyBinding, MouseButton, MouseDownEvent, ScrollStrategy, SharedString,
    StyledText, Subscription, UniformListScrollHandle, Window, actions, div, prelude::*, svg,
    uniform_list,
};
use namechanger_core::{RowResult, Status};
use namechanger_fs::SortBy;

use gpui_component::tooltip::Tooltip;

use crate::fields;
use crate::i18n::{self, Key};
use crate::theme::{self, FILE_ROW, HEADER, ICON_SM, STATUS_WIDTH, TEXT_BASE, TEXT_SM};

actions!(
    file_list,
    [
        SelectPrevious,
        SelectNext,
        SelectFirst,
        SelectLast,
        PageUp,
        PageDown,
        Copy
    ]
);

const CONTEXT: &str = "FileList";

/// Binds the list's keys. Call once per app run.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("home", SelectFirst, Some(CONTEXT)),
        KeyBinding::new("end", SelectLast, Some(CONTEXT)),
        KeyBinding::new("cmd-up", SelectFirst, Some(CONTEXT)),
        KeyBinding::new("cmd-down", SelectLast, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("cmd-c", Copy, Some(CONTEXT)),
    ]);
}

pub enum FileListEvent {
    /// The selected row, as an index into the shown rows.
    Selected(Option<usize>),
    /// The user clicked a sortable column header.
    Sort(SortBy),
}

impl EventEmitter<FileListEvent> for FileList {}

pub struct FileList {
    old: Arc<[SharedString]>,
    /// One result per old name, or empty until the first preview of these names arrives.
    new: Arc<[RowResult]>,
    /// What the open Smart Extract row finds in each old name, tinted in the Name column.
    marks: Option<Arc<[Option<Range<usize>>]>>,
    selected: Option<usize>,
    sort: (SortBy, bool),
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _focus_in: Subscription,
}

impl FileList {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        // A list reached by Tab shows where the keyboard is: the first row is selected, with
        // the focus ring.
        let focus_in = cx.on_focus(&focus, window, |this: &mut Self, _, cx| {
            if this.selected.is_none() {
                this.select(0, cx);
            }
        });
        Self {
            old: Arc::from([]),
            new: Arc::from([]),
            marks: None,
            selected: None,
            sort: (SortBy::Name, false),
            scroll: UniformListScrollHandle::new(),
            focus,
            _focus_in: focus_in,
        }
    }

    /// Shows other files. The previews go until [`FileList::set_previews`] brings new ones;
    /// the selection stays on its index, clamped.
    pub fn set_names(&mut self, old: Arc<[SharedString]>, cx: &mut Context<Self>) {
        self.old = old;
        self.new = Arc::from([]);
        self.marks = None;
        let selected = self
            .selected
            .filter(|_| !self.old.is_empty())
            .map(|index| index.min(self.old.len() - 1));
        if selected != self.selected {
            self.selected = selected;
            cx.emit(FileListEvent::Selected(selected));
        }
        cx.notify();
    }

    /// Shows new names. Previews for a different number of files than the list holds are
    /// ignored, they belong to an older import.
    pub fn set_previews(&mut self, new: Arc<[RowResult]>, cx: &mut Context<Self>) {
        if new.len() == self.old.len() {
            self.new = new;
            cx.notify();
        }
    }

    /// Tints a range of every old name, or nothing with `None`. Marks for a different number
    /// of files than the list holds are ignored.
    pub fn set_marks(
        &mut self,
        marks: Option<Arc<[Option<Range<usize>>]>>,
        cx: &mut Context<Self>,
    ) {
        self.marks = marks.filter(|marks| marks.len() == self.old.len());
        cx.notify();
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn set_sort(&mut self, sort: (SortBy, bool), cx: &mut Context<Self>) {
        self.sort = sort;
        cx.notify();
    }

    /// Selects the next conflicting row after the selection, wrapping around. Returns whether
    /// there is one.
    pub fn select_next_conflict(&mut self, cx: &mut Context<Self>) -> bool {
        let count = self.new.len();
        let start = self.selected.map_or(0, |index| index + 1);
        let next = (0..count)
            .map(|offset| (start + offset) % count.max(1))
            .find(|&index| self.new[index].status() == Status::Conflict);
        if let Some(index) = next {
            self.select(index, cx);
        }
        next.is_some()
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.old.is_empty() {
            return;
        }
        let index = index.min(self.old.len() - 1);
        if self.selected != Some(index) {
            self.selected = Some(index);
            cx.emit(FileListEvent::Selected(Some(index)));
        }
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn rows_per_page(&self) -> usize {
        let height = self.scroll.0.borrow().base_handle.bounds().size.height;
        ((height / FILE_ROW).floor() as usize).max(1)
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let index = match self.selected {
            Some(current) => current.saturating_add_signed(delta),
            None => 0,
        };
        self.select(index, cx);
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.selected else {
            return;
        };
        let name = self
            .new
            .get(index)
            .map_or_else(|| self.old[index].to_string(), |row| row.name().to_owned());
        cx.write_to_clipboard(ClipboardItem::new_string(name));
    }

    fn render_row(
        &self,
        index: usize,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme::tokens(cx);
        let p = t.p;
        let language = i18n::language(cx);
        let old_name = self.old[index].clone();
        let mark = self
            .marks
            .as_ref()
            .and_then(|marks| marks.get(index).cloned().flatten());
        let old = match mark {
            Some(mark) => StyledText::new(old_name.clone()).with_highlights([(
                mark,
                HighlightStyle {
                    background_color: Some(t.accent_tint.into()),
                    color: Some(p.text.into()),
                    ..Default::default()
                },
            )]),
            None => StyledText::new(old_name.clone()),
        };
        let row = self.new.get(index);
        let status = row.map_or(Status::Unchanged, RowResult::status);
        let quiet = status == Status::Unchanged;
        let new_name = match row {
            Some(row) if row.is_renamed() => {
                let changed: Range<usize> = row.changed_new();
                let text = StyledText::new(SharedString::from(row.name().to_owned()));
                if changed.is_empty() {
                    text
                } else {
                    text.with_highlights([(
                        changed,
                        HighlightStyle {
                            background_color: Some(t.accent_tint.into()),
                            ..Default::default()
                        },
                    )])
                }
            }
            _ => StyledText::new(old_name),
        };
        let (tone, icon) = match status {
            Status::Conflict => (Some(p.danger), Some("alert")),
            Status::Warning => (Some(p.warning), Some("alert")),
            Status::Renamed => (None, Some("check")),
            Status::Unchanged => (None, None),
        };
        let reason = row.and_then(|row| fields::reason(row.conflicts(), row.warnings(), language));
        let selected = self.selected == Some(index);
        div()
            .id(index)
            .w_full()
            .h(FILE_ROW)
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .text_size(TEXT_BASE)
            .border_b_1()
            .border_color(p.hairline)
            .relative()
            .when(selected, |row| row.bg(p.selected))
            .when(selected && focused, |row| {
                row.child(div().absolute().inset_0().border_1().border_color(t.accent))
            })
            .when(!selected, |row| row.hover(|style| style.bg(p.hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.select(index, cx);
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if quiet { p.faint } else { p.muted })
                    .child(old),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if quiet { p.faint } else { p.text })
                    .child(new_name),
            )
            .child(
                div()
                    .w(STATUS_WIDTH)
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(TEXT_SM)
                    .text_color(tone.unwrap_or(p.muted))
                    .children(icon.map(|name| {
                        svg()
                            .path(theme::icon(name))
                            .size(ICON_SM)
                            .flex_none()
                            .text_color(tone.unwrap_or(p.muted))
                    }))
                    .children(reason.map(|reason| {
                        let full = SharedString::from(reason);
                        div()
                            .id(("reason", index))
                            .min_w_0()
                            .truncate()
                            .tooltip({
                                let full = full.clone();
                                move |window, cx| Tooltip::new(full.clone()).build(window, cx)
                            })
                            .child(full)
                    })),
            )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let (by, descending) = self.sort;
        let arrow = (by == SortBy::Name).then(|| {
            svg()
                .path(theme::icon(if descending {
                    "arrow-down"
                } else {
                    "arrow-up"
                }))
                .size(ICON_SM)
                .text_color(p.muted)
        });
        let title = |key| {
            div()
                .min_w_0()
                .truncate()
                .text_color(p.muted)
                .child(i18n::t(cx, key))
        };
        div()
            .h(HEADER)
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .text_size(TEXT_SM)
            .font_weight(FontWeight::MEDIUM)
            .border_b_1()
            .border_color(p.rule)
            .child(
                div()
                    .id("sort-name")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        cx.emit(FileListEvent::Sort(SortBy::Name));
                    }))
                    .child(title(Key::ColumnName))
                    .children(arrow),
            )
            .child(div().flex_1().min_w_0().child(title(Key::ColumnNewName)))
            .child(
                div()
                    .w(STATUS_WIDTH)
                    .flex_none()
                    .child(title(Key::ColumnStatus)),
            )
    }
}

impl Focusable for FileList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FileList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(
                div()
                    .key_context(CONTEXT)
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
                    .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
                    .on_action(cx.listener(|this, _: &SelectFirst, _, cx| this.select(0, cx)))
                    .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                        this.select(usize::MAX, cx);
                    }))
                    .on_action(cx.listener(|this, _: &PageUp, _, cx| {
                        let page = this.rows_per_page() as isize;
                        this.step(-page, cx);
                    }))
                    .on_action(cx.listener(|this, _: &PageDown, _, cx| {
                        let page = this.rows_per_page() as isize;
                        this.step(page, cx);
                    }))
                    .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
                    .flex_1()
                    .min_h_0()
                    .child(
                        uniform_list(
                            "files",
                            self.old.len(),
                            cx.processor(|this, range: Range<usize>, window, cx| {
                                let focused = this.focus.is_focused(window);
                                range
                                    .map(|index| this.render_row(index, focused, cx))
                                    .collect()
                            }),
                        )
                        .track_scroll(&self.scroll)
                        .size_full(),
                    ),
            )
    }
}

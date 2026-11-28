//! The file list: a virtualized list of old and new names, the changed span of each new name
//! tinted, one tab stop with arrow keys inside.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, Context, FocusHandle, HighlightStyle, KeyBinding, MouseButton, MouseDownEvent,
    ScrollStrategy, SharedString, StyledText, UniformListScrollHandle, Window, actions, div,
    prelude::*, uniform_list,
};

use crate::theme::{
    ACCENT_TEXT, ACCENT_TINT, FAINT, FILE_ROW, HAIRLINE, MUTED, SELECTION, SURFACE, TEXT, TEXT_SM,
};

actions!(
    file_list,
    [
        SelectPrevious,
        SelectNext,
        SelectFirst,
        SelectLast,
        PageUp,
        PageDown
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
    ]);
}

/// A new name and the byte range in it that differs from the old name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub name: SharedString,
    pub changed: Range<usize>,
}

impl Preview {
    /// The name unchanged.
    pub fn same(name: SharedString) -> Self {
        Self {
            name,
            changed: 0..0,
        }
    }
}

pub struct FileList {
    old: Arc<[SharedString]>,
    /// One preview per old name, or empty until the first preview arrives.
    new: Arc<[Preview]>,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl FileList {
    pub fn new(old: Arc<[SharedString]>, cx: &mut Context<Self>) -> Self {
        Self {
            old,
            new: Arc::from([]),
            selected: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn old_names(&self) -> &Arc<[SharedString]> {
        &self.old
    }

    /// Shows new names. Previews for a different number of files than the list holds are
    /// ignored, they belong to an older import.
    pub fn set_previews(&mut self, new: Arc<[Preview]>, cx: &mut Context<Self>) {
        if new.len() == self.old.len() {
            self.new = new;
            cx.notify();
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The list's scroll position, for benchmarks that scroll it programmatically.
    pub fn scroll_handle(&self) -> &UniformListScrollHandle {
        &self.scroll
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.old.is_empty() {
            return;
        }
        let index = index.min(self.old.len() - 1);
        self.selected = Some(index);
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

    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let old = self.old[index].clone();
        let preview = self.new.get(index);
        let changed = preview.is_some_and(|preview| !preview.changed.is_empty());
        let new_name = match preview {
            Some(preview) if changed => StyledText::new(preview.name.clone()).with_highlights([(
                preview.changed.clone(),
                HighlightStyle {
                    color: Some(ACCENT_TEXT.into()),
                    background_color: Some(ACCENT_TINT.into()),
                    ..Default::default()
                },
            )]),
            Some(preview) => StyledText::new(preview.name.clone()),
            None => StyledText::new(old.clone()),
        };
        div()
            .id(index)
            .w_full()
            .h(FILE_ROW)
            .px_3()
            .flex()
            .items_center()
            .gap_4()
            .text_size(TEXT_SM)
            .border_b_1()
            .border_color(HAIRLINE)
            .when(self.selected == Some(index), |row| row.bg(SELECTION))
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
                    .text_color(if changed { MUTED } else { FAINT })
                    .child(old),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if changed { TEXT } else { FAINT })
                    .child(new_name),
            )
    }
}

impl Render for FileList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .size_full()
            .bg(SURFACE)
            .child(
                uniform_list(
                    "files",
                    self.old.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        range.map(|index| this.render_row(index, cx)).collect()
                    }),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            )
    }
}

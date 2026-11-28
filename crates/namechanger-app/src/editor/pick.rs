//! Pick by example: the selected file's name as a row of characters. Drag across what Smart
//! Extract should find, or move with left and right and extend with shift, and core infers
//! a pattern that finds the same thing in every name.
//!
//! gpui has no selectable text, so every character is its own cell.

use gpui::{
    AnyElement, App, Context, FocusHandle, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    SharedString, Window, div, prelude::*, px,
};
use namechanger_core::PartKind;
use namechanger_core::rules::SmartPattern;

use super::RuleEditor;
use super::model::RowId;
use crate::i18n::Key;
use crate::theme::{self, RADIUS, TEXT_SM};

gpui::actions!(span_picker, [Left, Right, ExtendLeft, ExtendRight]);

const CONTEXT: &str = "SpanPicker";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("shift-left", ExtendLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", ExtendRight, Some(CONTEXT)),
    ]);
}

/// The selection in the picked name, in characters: from `anchor` to `cursor`, both included.
pub struct Pick {
    anchor: usize,
    cursor: usize,
    /// Whether anything is selected yet.
    active: bool,
    dragging: bool,
    /// Whether the last inference found no pattern.
    failed: bool,
    focus: FocusHandle,
}

impl Pick {
    pub fn new(cx: &mut Context<RuleEditor>) -> Self {
        Self {
            anchor: 0,
            cursor: 0,
            active: false,
            dragging: false,
            failed: false,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn reset(&mut self) {
        self.anchor = 0;
        self.cursor = 0;
        self.active = false;
        self.dragging = false;
        self.failed = false;
    }

    fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor) + 1
    }
}

impl RuleEditor {
    /// Infers a pattern from the selection and makes it the row's custom pattern.
    fn infer(&mut self, id: RowId, cx: &mut Context<Self>) {
        let Some((_, index)) = self.files.selected.as_ref() else {
            return;
        };
        let index = *index;
        let Some(stem) = self.files.stems.get(index) else {
            return;
        };
        let chars: Vec<(usize, char)> = stem.char_indices().collect();
        let range = self.pick.range();
        let Some(start) = chars.get(range.start).map(|(at, _)| *at) else {
            return;
        };
        let end = chars.get(range.end).map_or(stem.len(), |(at, _)| *at);
        let samples: Vec<&str> = self.files.stems.iter().map(String::as_str).collect();
        let inferred = namechanger_core::infer_pattern(&samples, index, start..end);
        self.pick.failed = inferred.is_none();
        if let Some(regex) = inferred {
            self.edit(
                None,
                |rules| match rules.part_mut(id) {
                    Some(PartKind::SmartExtract(smart)) => {
                        smart.pattern = SmartPattern::Custom;
                        smart.regex = Some(regex);
                        true
                    }
                    _ => false,
                },
                cx,
            );
            self.reload_field("regex");
            cx.emit(super::EditorEvent::Expanded);
        }
        cx.notify();
    }

    fn pick_step(&mut self, id: RowId, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let len = self
            .files
            .selected
            .as_ref()
            .and_then(|(_, index)| self.files.stems.get(*index))
            .map_or(0, |stem| stem.chars().count());
        if len == 0 {
            return;
        }
        let cursor = if self.pick.active {
            self.pick.cursor.saturating_add_signed(delta).min(len - 1)
        } else {
            0
        };
        self.pick.cursor = cursor;
        if !extend || !self.pick.active {
            self.pick.anchor = cursor;
        }
        self.pick.active = true;
        if extend {
            self.infer(id, cx);
        }
        cx.notify();
    }

    pub(super) fn render_pick(
        &mut self,
        id: RowId,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = theme::tokens(cx);
        let p = t.p;
        let language = self.language(cx);
        let stem = self
            .files
            .selected
            .as_ref()
            .and_then(|(_, index)| self.files.stems.get(*index))
            .cloned();
        let title = div()
            .text_size(TEXT_SM)
            .text_color(p.muted)
            .child(language.text(Key::PickTitle));
        let Some(stem) = stem else {
            return div()
                .flex()
                .flex_col()
                .gap_1()
                .child(title)
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.faint)
                        .child(language.text(Key::PickNoFile)),
                )
                .into_any_element();
        };
        let range = self.pick.active.then(|| self.pick.range());
        let focused = self.pick.focus.is_focused(window);
        let cells: Vec<_> = stem
            .chars()
            .enumerate()
            .map(|(index, character)| {
                let chosen = range.as_ref().is_some_and(|range| range.contains(&index));
                let cursor = self.pick.active && focused && index == self.pick.cursor;
                div()
                    .id(("pick", index))
                    .h(px(26.))
                    .min_w(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(chosen, |cell| cell.bg(t.accent_tint))
                    .when(cursor, |cell| cell.border_b_2().border_color(t.accent))
                    .text_color(if chosen { p.text } else { p.muted })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&this.pick.focus, cx);
                            if event.modifiers.shift && this.pick.active {
                                this.pick.cursor = index;
                            } else {
                                this.pick.anchor = index;
                                this.pick.cursor = index;
                            }
                            this.pick.active = true;
                            this.pick.dragging = true;
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        if this.pick.dragging
                            && event.pressed_button == Some(MouseButton::Left)
                            && this.pick.cursor != index
                        {
                            this.pick.cursor = index;
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if std::mem::take(&mut this.pick.dragging) {
                                this.infer(id, cx);
                            }
                        }),
                    )
                    // A space would collapse to nothing in its cell.
                    .child(SharedString::from(if character == ' ' {
                        "\u{2423}".to_owned()
                    } else {
                        character.to_string()
                    }))
            })
            .collect();
        let failed = self.pick.failed.then(|| {
            div()
                .text_size(TEXT_SM)
                .text_color(p.warning)
                .child(language.text(Key::PickFailed))
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(title)
            .child(
                div()
                    .id(("pick-name", id))
                    .key_context(CONTEXT)
                    .track_focus(&self.pick.focus)
                    .on_action(cx.listener(move |this, _: &Left, _, cx| {
                        this.pick_step(id, -1, false, cx);
                    }))
                    .on_action(cx.listener(move |this, _: &Right, _, cx| {
                        this.pick_step(id, 1, false, cx);
                    }))
                    .on_action(cx.listener(move |this, _: &ExtendLeft, _, cx| {
                        this.pick_step(id, -1, true, cx);
                    }))
                    .on_action(cx.listener(move |this, _: &ExtendRight, _, cx| {
                        this.pick_step(id, 1, true, cx);
                    }))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if std::mem::take(&mut this.pick.dragging) {
                                this.infer(id, cx);
                            }
                        }),
                    )
                    .px_1p5()
                    .py_1()
                    .flex()
                    .flex_wrap()
                    .rounded(RADIUS)
                    .bg(p.surface)
                    .border_1()
                    .border_color(if focused { t.accent } else { p.rule })
                    .cursor_text()
                    .children(cells),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(p.faint)
                    .child(language.text(Key::PickHint)),
            )
            .children(failed)
            .into_any_element()
    }
}

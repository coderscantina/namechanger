//! The inspector: every metadata field of the selected file. Selecting a file reads all field
//! groups for it on the background executor; checksums follow in a second, cancellable read,
//! so a large file does not hold back the rest.

use std::sync::Arc;

use gpui::{
    AppContext, ClickEvent, Context, EventEmitter, FontWeight, SharedString, Task, Window, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Icon, Sizable};
use namechanger_core::{Field, Item, ItemKind, Metadata, MetadataSource};
use namechanger_meta::{CancelToken, Meta};

use crate::fields::{self, GROUPS};
use crate::i18n::{self, Key};
use crate::theme::{self, HEADER, TEXT_BASE, TEXT_SM};

/// The label column of a field row, wide enough for the longest German label.
const LABEL_WIDTH: gpui::Pixels = px(112.);

pub enum InspectorEvent {
    /// The "+" on a field: add it as a part at the rule selection.
    AddField(Field),
}

impl EventEmitter<InspectorEvent> for Inspector {}

pub struct Inspector {
    meta: Arc<Meta>,
    item: Option<Item>,
    /// Everything but the checksums, once read. `None` while reading.
    values: Option<Metadata>,
    hashes: Option<Metadata>,
    cancel: CancelToken,
    _tasks: Vec<Task<()>>,
}

impl Inspector {
    pub fn new(meta: Arc<Meta>) -> Self {
        Self {
            meta,
            item: None,
            values: None,
            hashes: None,
            cancel: CancelToken::new(),
            _tasks: Vec::new(),
        }
    }

    /// Shows `item`, or the empty state for `None`. Reading the previous item stops.
    pub fn show(&mut self, item: Option<Item>, cx: &mut Context<Self>) {
        if item == self.item {
            return;
        }
        self.cancel.cancel();
        self.cancel = CancelToken::new();
        self.item = item.clone();
        self.values = None;
        self.hashes = None;
        self._tasks.clear();
        cx.notify();
        let Some(item) = item else {
            return;
        };
        let fields: Vec<Field> = GROUPS
            .iter()
            .flat_map(|(_, fields)| fields.iter().copied())
            .collect();
        let (plain, hashes): (Vec<Field>, Vec<Field>) = fields
            .into_iter()
            .partition(|field| !matches!(field, Field::Hash(_)));

        let meta = self.meta.clone();
        let read = item.clone();
        self._tasks.push(cx.spawn(async move |this, cx| {
            let values = cx
                .background_spawn(async move { meta.fetch(&read, &plain).unwrap_or_default() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.item.as_ref() == Some(&item) {
                    this.values = Some(values);
                    cx.notify();
                }
            });
        }));

        if self
            .item
            .as_ref()
            .is_some_and(|item| item.kind == ItemKind::File)
        {
            let meta = self.meta.clone();
            let cancel = self.cancel.clone();
            let Some(item) = self.item.clone() else {
                return;
            };
            self._tasks.push(cx.spawn(async move |this, cx| {
                let read = item.clone();
                let hashes = cx
                    .background_spawn(async move {
                        meta.load(std::slice::from_ref(&read), &hashes, &cancel, &|_| {})
                            .ok()
                            .and_then(|mut results| results.pop())
                            .and_then(Result::ok)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.item.as_ref() == Some(&item) {
                        this.hashes = Some(hashes.unwrap_or_default());
                        cx.notify();
                    }
                });
            }));
        }
    }

    fn render_field(
        &self,
        field: Field,
        value: Option<String>,
        loading: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = theme::tokens(cx).p;
        let label = i18n::t(cx, fields::label(field));
        // Checksums are too long to share a line with their label.
        let mono = matches!(field, Field::Hash(_));
        let group = SharedString::from(format!("field-{field:?}"));
        // Over the value's end rather than beside it, so values keep the full width and a
        // date and time stay on one line.
        let add = div()
            .absolute()
            .top_0()
            .right_0()
            .rounded(px(6.))
            .bg(p.raised)
            .opacity(0.)
            .group_hover(group.clone(), |style| style.opacity(1.))
            .child(
                Button::new(SharedString::from(format!("add-{field:?}")))
                    .ghost()
                    .xsmall()
                    .icon(Icon::empty().path(theme::icon("plus")))
                    .tooltip(i18n::t(cx, Key::TipAddField))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(InspectorEvent::AddField(field));
                    })),
            );
        let row = div()
            .flex()
            .when(mono, |row| row.flex_col().gap_0p5())
            .when(!mono, |row| row.gap_3().items_start())
            .child(
                div()
                    .when(!mono, |label| label.w(LABEL_WIDTH).flex_none())
                    .text_size(TEXT_SM)
                    .text_color(p.muted)
                    .child(label),
            )
            .child(match value {
                Some(value) => div()
                    .flex_1()
                    .min_w_0()
                    .text_size(TEXT_BASE)
                    .text_color(p.text)
                    .when(mono, |value| {
                        value.text_size(TEXT_SM).font_family(theme::MONO)
                    })
                    .overflow_hidden()
                    .whitespace_normal()
                    .child(value),
                None => div()
                    .flex_1()
                    .text_size(TEXT_BASE)
                    .text_color(p.faint)
                    .child(if loading { "…" } else { "–" }),
            });
        div().group(group).relative().child(row).child(add)
    }
}

impl Render for Inspector {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let header = div()
            .h(HEADER)
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(p.hairline)
            .font_weight(FontWeight::MEDIUM)
            .child(i18n::t(cx, Key::InspectorTitle));
        let body = div()
            .id("inspector-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_5();
        let Some(item) = &self.item else {
            return div().size_full().flex().flex_col().child(header).child(
                body.child(
                    div()
                        .text_color(p.muted)
                        .child(i18n::t(cx, Key::InspectorEmpty)),
                ),
            );
        };

        let name: SharedString = item
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        let folder = item
            .path
            .parent()
            .map(|parent| parent.display().to_string())
            .unwrap_or_default();
        let kind_key = match item.kind {
            ItemKind::File => Key::KindFile,
            ItemKind::Folder => Key::KindFolder,
            ItemKind::Package => Key::KindPackage,
            ItemKind::Symlink => Key::KindSymlink,
        };
        let mut sections = Vec::new();
        sections.push(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .whitespace_normal()
                        .child(name),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.muted)
                        .whitespace_normal()
                        .child(format!("{} · {folder}", language.text(kind_key))),
                )
                .into_any_element(),
        );

        for (group, group_fields) in GROUPS {
            let hashes = matches!(group_fields.first(), Some(Field::Hash(_)));
            if hashes && item.kind != ItemKind::File {
                continue;
            }
            let source = if hashes { &self.hashes } else { &self.values };
            let loading = source.is_none();
            let found: Vec<(Field, Option<String>)> = group_fields
                .iter()
                .map(|&field| {
                    let value = source
                        .as_ref()
                        .and_then(|values| values.get(field))
                        .map(|value| fields::value(field, value, language));
                    (field, value)
                })
                .collect();
            let any = found.iter().any(|(_, value)| value.is_some());
            // The file group and the checksums always show; the others only for files that
            // carry them, once read.
            let always = group == Key::GroupFile || hashes;
            if !always && !any {
                continue;
            }
            let rows: Vec<_> = found
                .into_iter()
                .filter(|(_, value)| always || value.is_some())
                .map(|(field, value)| self.render_field(field, value, loading, cx))
                .collect();
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.muted)
                            .child(language.text(group)),
                    )
                    .children(rows)
                    .into_any_element(),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(body.children(sections))
    }
}

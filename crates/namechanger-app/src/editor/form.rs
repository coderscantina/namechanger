//! The editor of an open row: every parameter of its part or change from the rule model, a
//! date format field with its token reference, the Reformat Date scan, and the row's result
//! for the selected file at the bottom.
//!
//! Fields write into the list as the user types. Typing in one field is one undo step.

use std::str::FromStr;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, SharedString, Window, canvas, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::popover::Popover;
use gpui_component::switch::Switch;
use gpui_component::{Icon, Selectable, Sizable};
use namechanger_core::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};
use namechanger_core::rules::{
    DateSource, Edge, ExtensionMode, HexCase, InsertAt, MoveSelect, MoveTo, Occurrence,
    SerializerScope, SizeUnit, SmartPattern, TextCase,
};
use namechanger_core::{ChangeKind, DateFormat, Field, PartKind, RuleErrorKind};

use super::catalog::DEFAULT_FORMAT;
use super::model::RowId;
use super::summary;
use super::{RuleEditor, model::Rules};
use crate::fields;
use crate::i18n::{Key, Language};
use crate::theme::{self, RADIUS, TEXT_SM};

/// A parameter of the open row: the row, the parameter's preset key, and its label.
#[derive(Clone, Copy)]
struct Param(RowId, &'static str, Key);

/// Writes a typed value into the open row's part or change.
#[derive(Clone, Copy)]
enum Set {
    Part(fn(&mut PartKind, &str)),
    Change(fn(&mut ChangeKind, &str)),
}

impl Set {
    fn apply(self, rules: &mut Rules, id: RowId, value: &str) -> bool {
        match self {
            Self::Part(set) => rules.part_mut(id).is_some_and(|kind| {
                let before = kind.clone();
                set(kind, value);
                *kind != before
            }),
            Self::Change(set) => rules.change_mut(id).is_some_and(|kind| {
                let before = kind.clone();
                set(kind, value);
                *kind != before
            }),
        }
    }
}

/// The label of a parameter by its preset key, for "Fill in …" errors.
pub fn param_label(key: &str) -> Key {
    match key {
        "index" => Key::ParamIndex,
        "match" => Key::ParamMatch,
        "text" => Key::ParamText,
        "length" => Key::ParamLength,
        "regex" => Key::ParamRegex,
        "pattern" => Key::ParamPattern,
        "level" => Key::ParamLevel,
        "from" => Key::ParamReadAs,
        _ => Key::ParamText,
    }
}

fn number<T: FromStr>(value: &str) -> Option<T> {
    value.trim().parse().ok()
}

/// `None` for an empty field, else the number; text that is no number keeps the old value.
fn optional<T: FromStr>(value: &str, old: Option<T>) -> Option<T> {
    if value.trim().is_empty() {
        None
    } else {
        number(value).or(old)
    }
}

/// Date tokens with their label, in the order the reference lists them.
const TOKENS: [(&str, Key); 12] = [
    ("YYYY", Key::TokenYyyy),
    ("YY", Key::TokenYy),
    ("MMMM", Key::TokenMmmm),
    ("MMM", Key::TokenMmm),
    ("MM", Key::TokenMm),
    ("M", Key::TokenM),
    ("DD", Key::TokenDd),
    ("D", Key::TokenD),
    ("HH", Key::TokenHh),
    ("mm", Key::TokenMin),
    ("ss", Key::TokenSs),
    ("WW", Key::TokenWw),
];

impl RuleEditor {
    /// The text field for `key`, made on first use with `value`. Its edits go through `set`.
    fn input(
        &mut self,
        Param(id, key, _): Param,
        value: &str,
        placeholder: Option<Key>,
        set: Set,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if self.form.row != Some(id) {
            let focus_first = self.form.focus_first;
            self.clear_form();
            self.form.row = Some(id);
            self.form.focus_first = focus_first;
        }
        if let Some((_, input)) = self.form.inputs.iter().find(|(k, _)| *k == key) {
            return input.clone();
        }
        let language = self.language(cx);
        let value = value.to_owned();
        let input = cx.new(|cx| {
            let state = InputState::new(window, cx);
            let state = match placeholder {
                Some(key) => state.placeholder(language.text(key)),
                None => state,
            };
            let mut state = state;
            state.set_value(value, window, cx);
            state
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            move |this, input, event, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    this.edit(Some((id, key)), |rules| set.apply(rules, id, &value), cx);
                }
                InputEvent::PressEnter { .. } => this.collapse(window, cx),
                InputEvent::Focus | InputEvent::Blur => this.history.break_run(),
            },
        );
        if std::mem::take(&mut self.form.focus_first) {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        self.form.inputs.push((key, input.clone()));
        self.form.subscriptions.push(subscription);
        input
    }

    /// Forgets one field, so it reloads its value from the list on the next render.
    pub(super) fn reload_field(&mut self, key: &str) {
        if let Some(at) = self.form.inputs.iter().position(|(k, _)| *k == key) {
            self.form.inputs.remove(at);
            drop(self.form.subscriptions.remove(at));
        }
    }

    fn text_field(
        &mut self,
        param: Param,
        value: &str,
        set: Set,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self.input(param, value, None, set, window, cx);
        labelled(param.2, Input::new(&input), cx)
    }

    fn mono_field(
        &mut self,
        param: Param,
        value: &str,
        set: Set,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self.input(param, value, None, set, window, cx);
        labelled(param.2, Input::new(&input).font_family(theme::MONO), cx)
    }

    fn number_field(
        &mut self,
        param: Param,
        value: Option<String>,
        placeholder: Option<Key>,
        set: Set,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = self.input(
            param,
            value.as_deref().unwrap_or_default(),
            placeholder,
            set,
            window,
            cx,
        );
        labelled(param.2, Input::new(&input), cx)
    }

    /// A date format field with the token reference beside it.
    fn format_field(
        &mut self,
        param: Param,
        value: &str,
        set: Set,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Param(id, key, label) = param;
        let input = self.input(param, value, None, set, window, cx);
        let language = self.language(cx);
        let p = theme::tokens(cx).p;
        let sample = self.sample_date();
        let target = input.clone();
        let editor = cx.entity().downgrade();
        let field = self.field.clone();
        let bottom = field.get().bottom();
        // The reference opens under the field at its width: the trigger reaches over the
        // field's right padding and border, so the right-anchored card lines up with its edge.
        let edge = px(11.);
        let tokens = Popover::new(("tokens", id))
            .anchor(gpui::Anchor::TopRight)
            .trigger_style(gpui::StyleRefinement::default().mr(-edge).pr(edge))
            .w(self.field.get().size.width.max(px(240.)))
            .p_2()
            .trigger(
                Button::new(("tokens-button", id))
                    .ghost()
                    .xsmall()
                    .icon(Icon::empty().path(theme::icon("help")))
                    .tooltip(language.text(Key::TipTokens)),
            )
            .content(move |_, window, _| {
                // Below the field down to the window's edge, less the title and the padding;
                // the list scrolls where a small window leaves less.
                let room = window.viewport_size().height - bottom - px(72.);
                let rows: Vec<_> = TOKENS
                    .iter()
                    .map(|(token, words)| {
                        let mut example = String::new();
                        DateFormat::parse(token).format(sample, language.locale(), &mut example);
                        let insert = target.clone();
                        let editor = editor.clone();
                        let token = *token;
                        div()
                            .id(SharedString::from(format!("token-{token}")))
                            .h(px(28.))
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|style| style.bg(p.chosen))
                            .on_click(move |_, window, cx| {
                                let value = insert.update(cx, |input, cx| {
                                    input.insert(token, window, cx);
                                    input.value().to_string()
                                });
                                let _ = editor.update(cx, |this, cx| {
                                    this.edit(
                                        Some((id, key)),
                                        |rules| set.apply(rules, id, &value),
                                        cx,
                                    );
                                });
                            })
                            .child(
                                div()
                                    .w(px(40.))
                                    .flex_none()
                                    .text_size(TEXT_SM)
                                    .font_family(theme::MONO)
                                    .child(token),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(TEXT_SM)
                                    .text_color(p.muted)
                                    .child(language.text(*words)),
                            )
                            .child(div().flex_none().text_size(TEXT_SM).child(example))
                    })
                    .collect();
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_2()
                            .font_weight(FontWeight::MEDIUM)
                            .child(language.text(Key::TokensTitle)),
                    )
                    .child(
                        div()
                            .id("token-list")
                            .max_h(room.max(px(120.)))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .children(rows)
                            .child(
                                div()
                                    .px_2()
                                    .pt_2()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .text_size(TEXT_SM)
                                    .text_color(p.muted)
                                    .child(format!("'…'  {}", language.text(Key::TokenQuote)))
                                    .child(format!("Z  {}", language.text(Key::TokenZ))),
                            ),
                    )
            });
        let measured = div()
            .relative()
            .child(
                canvas(
                    move |bounds, window, _| {
                        if field.get() != bounds {
                            field.set(bounds);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(Input::new(&input).suffix(tokens));
        labelled(label, measured, cx)
    }

    /// The date the token examples show: the selected file's modified time, else now.
    fn sample_date(&self) -> jiff::civil::DateTime {
        let at = self
            .files
            .selected
            .as_ref()
            .map_or_else(jiff::Timestamp::now, |(item, _)| item.modified);
        at.to_zoned_datetime(jiff::tz::TimeZone::system())
            .datetime()
    }

    /// A menu of options showing the current one.
    fn choice<V: Copy + PartialEq + 'static>(
        &self,
        param: Param,
        current: V,
        options: Vec<(V, String)>,
        set: fn(&mut Rules, RowId, V) -> bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Param(id, key, label) = param;
        let shown = options
            .iter()
            .find(|(value, _)| *value == current)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        let entity = cx.entity().downgrade();
        let button = Button::new(SharedString::from(format!("choice-{id}-{key}")))
            .outline()
            .dropdown_caret(true)
            .label(shown)
            .w_full()
            .dropdown_menu(move |menu, _, _| {
                options.iter().fold(menu, |menu, (value, label)| {
                    let value = *value;
                    let entity = entity.clone();
                    menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(value == current)
                            .on_click(move |_, _, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    this.edit(None, |rules| set(rules, id, value), cx);
                                    this.reload_field("format");
                                });
                            }),
                    )
                })
            });
        labelled(label, button, cx)
    }

    fn switch(
        &self,
        param: Param,
        checked: bool,
        set: fn(&mut Rules, RowId, bool) -> bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Param(id, key, label) = param;
        let entity = cx.entity().downgrade();
        let language = self.language(cx);
        Switch::new(SharedString::from(format!("switch-{id}-{key}")))
            .checked(checked)
            .label(language.text(label))
            .on_click(move |checked, _, cx| {
                let checked = *checked;
                let _ = entity.update(cx, |this, cx| {
                    this.edit(None, |rules| set(rules, id, checked), cx);
                });
            })
            .into_any_element()
    }

    /// The open row's form.
    pub(super) fn render_body(
        &mut self,
        id: RowId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = self.language(cx);
        let p = theme::tokens(cx).p;
        let mut fields: Vec<AnyElement> = Vec::new();
        if let Some(part) = self.rules.part(id).map(|part| part.kind.clone()) {
            self.part_fields(id, &part, language, &mut fields, window, cx);
        } else if let Some(change) = self.rules.change(id).map(|change| change.kind.clone()) {
            self.change_fields(id, &change, language, &mut fields, window, cx);
        }
        // Nothing to type in: keep the keyboard on the rows.
        self.form.focus_first = false;

        let error = self.error_for(id).cloned().map(|kind| {
            let mono = matches!(kind, RuleErrorKind::InvalidRegex(_));
            div()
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
                .whitespace_normal()
                .when(mono, |box_| box_.font_family(theme::MONO))
                .child(self.error_text(&kind, language))
        });
        let sample = match (&self.files.selected, &self.sample) {
            (Some((item, _)), sample) => {
                let name = item
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let value = match sample {
                    Some(value) if !value.is_empty() => {
                        div().text_color(p.text).child(value.clone())
                    }
                    _ => div()
                        .text_color(p.faint)
                        .child(language.text(Key::SampleEmpty)),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(p.muted)
                            .truncate()
                            .child(language.fill(Key::SampleLabel, &[("name", &name)])),
                    )
                    .child(value.font_weight(FontWeight::MEDIUM).whitespace_normal())
            }
            (None, _) => div()
                .text_size(TEXT_SM)
                .text_color(p.muted)
                .child(language.text(Key::SampleNone)),
        };
        // A part's summary names what it shows; a change's often only its effect.
        let kind = self
            .rules
            .change(id)
            .map(|change| summary::change_name(&change.kind));
        div()
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .children(kind.map(|kind| {
                div()
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(language.text(kind))
            }))
            .children(fields)
            .children(error)
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(p.hairline)
                    .child(sample),
            )
            .into_any_element()
    }

    fn part_fields(
        &mut self,
        id: RowId,
        part: &PartKind,
        language: Language,
        out: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = |key| language.text(key).to_owned();
        let fallback =
            |this: &mut Self, value: &str, window: &mut Window, cx: &mut Context<Self>| {
                this.text_field(
                    Param(id, "fallback", Key::ParamFallback),
                    value,
                    Set::Part(|kind, v| match kind {
                        PartKind::Date(p) => p.fallback = v.into(),
                        PartKind::Exif(p) => p.fallback = v.into(),
                        PartKind::Audio(p) => p.fallback = v.into(),
                        PartKind::Pdf(p) => p.fallback = v.into(),
                        PartKind::File(p) => p.fallback = v.into(),
                        PartKind::SmartExtract(p) => p.fallback = v.into(),
                        PartKind::Hash(p) => p.fallback = v.into(),
                        PartKind::PathComponent(p) => p.fallback = v.into(),
                        _ => {}
                    }),
                    window,
                    cx,
                )
            };
        let format_set = Set::Part(|kind, v| match kind {
            PartKind::Date(p) => p.format = v.into(),
            PartKind::Exif(p) => p.format = Some(v.into()),
            PartKind::Pdf(p) => p.format = Some(v.into()),
            PartKind::File(p) => p.format = Some(v.into()),
            _ => {}
        });
        match part {
            PartKind::Text(text) => out.push(self.text_field(
                Param(id, "text", Key::ParamText),
                &text.text,
                Set::Part(|kind, v| {
                    if let PartKind::Text(p) = kind {
                        p.text = v.into();
                    }
                }),
                window,
                cx,
            )),
            PartKind::Original => {}
            PartKind::Date(date) => {
                let sources = [
                    DateSource::ExifTaken,
                    DateSource::Created,
                    DateSource::Modified,
                    DateSource::Added,
                    DateSource::Now,
                ]
                .map(|s| (s, t(summary::date_source(s))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "source", Key::ParamSource),
                    date.source,
                    sources,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Date(p)) if p.source != v => {
                            p.source = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(self.format_field(
                    Param(id, "format", Key::ParamFormat),
                    &date.format,
                    format_set,
                    window,
                    cx,
                ));
                out.push(fallback(self, &date.fallback, window, cx));
            }
            PartKind::Serializer(serial) => {
                out.push(self.number_field(
                    Param(id, "start", Key::ParamStart),
                    Some(serial.start.to_string()),
                    None,
                    Set::Part(|kind, v| {
                        if let (PartKind::Serializer(p), Some(n)) = (kind, number(v)) {
                            p.start = n;
                        }
                    }),
                    window,
                    cx,
                ));
                out.push(self.number_field(
                    Param(id, "step", Key::ParamStep),
                    Some(serial.step.to_string()),
                    None,
                    Set::Part(|kind, v| {
                        if let (PartKind::Serializer(p), Some(n)) = (kind, number(v)) {
                            p.step = n;
                        }
                    }),
                    window,
                    cx,
                ));
                out.push(self.number_field(
                    Param(id, "padding", Key::ParamPadding),
                    Some(serial.padding.to_string()),
                    None,
                    Set::Part(|kind, v| {
                        if let PartKind::Serializer(p) = kind {
                            p.padding = if v.trim().is_empty() {
                                0
                            } else {
                                number(v).unwrap_or(p.padding)
                            };
                        }
                    }),
                    window,
                    cx,
                ));
                let scopes = [SerializerScope::List, SerializerScope::Folder]
                    .map(|s| (s, t(summary::scope(s))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "scope", Key::ParamScope),
                    serial.scope,
                    scopes,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Serializer(p)) if p.scope != v => {
                            p.scope = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
            }
            PartKind::Exif(exif) => {
                let options = [
                    ExifField::Taken,
                    ExifField::CameraMake,
                    ExifField::CameraModel,
                    ExifField::LensModel,
                    ExifField::Iso,
                    ExifField::Aperture,
                    ExifField::Shutter,
                    ExifField::FocalLength,
                    ExifField::Width,
                    ExifField::Height,
                ]
                .map(|f| (f, t(fields::label(Field::Exif(f)))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "field", Key::ParamField),
                    exif.field,
                    options,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Exif(p)) if p.field != v => {
                            p.field = v;
                            p.format = (v == ExifField::Taken)
                                .then(|| p.format.take().unwrap_or_else(|| DEFAULT_FORMAT.into()));
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if let Some(format) = &exif.format {
                    out.push(self.format_field(
                        Param(id, "format", Key::ParamFormat),
                        format,
                        format_set,
                        window,
                        cx,
                    ));
                }
                out.push(fallback(self, &exif.fallback, window, cx));
            }
            PartKind::Audio(audio) => {
                let options = [
                    AudioField::Title,
                    AudioField::Artist,
                    AudioField::AlbumArtist,
                    AudioField::Album,
                    AudioField::Track,
                    AudioField::Disc,
                    AudioField::Year,
                    AudioField::Genre,
                ]
                .map(|f| (f, t(fields::label(Field::Audio(f)))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "field", Key::ParamField),
                    audio.field,
                    options,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Audio(p)) if p.field != v => {
                            p.field = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if matches!(audio.field, AudioField::Track | AudioField::Disc) {
                    out.push(self.number_field(
                        Param(id, "padding", Key::ParamPadding),
                        Some(audio.padding.to_string()),
                        None,
                        Set::Part(|kind, v| {
                            if let PartKind::Audio(p) = kind {
                                p.padding = if v.trim().is_empty() {
                                    0
                                } else {
                                    number(v).unwrap_or(p.padding)
                                };
                            }
                        }),
                        window,
                        cx,
                    ));
                }
                out.push(fallback(self, &audio.fallback, window, cx));
            }
            PartKind::Pdf(pdf) => {
                let options = [
                    PdfField::Title,
                    PdfField::Author,
                    PdfField::Subject,
                    PdfField::Created,
                    PdfField::Pages,
                ]
                .map(|f| (f, t(fields::label(Field::Pdf(f)))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "field", Key::ParamField),
                    pdf.field,
                    options,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Pdf(p)) if p.field != v => {
                            p.field = v;
                            p.format = (v == PdfField::Created)
                                .then(|| p.format.take().unwrap_or_else(|| DEFAULT_FORMAT.into()));
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if let Some(format) = &pdf.format {
                    out.push(self.format_field(
                        Param(id, "format", Key::ParamFormat),
                        format,
                        format_set,
                        window,
                        cx,
                    ));
                }
                out.push(fallback(self, &pdf.fallback, window, cx));
            }
            PartKind::File(file) => {
                let options = [
                    FileField::Size,
                    FileField::Kind,
                    FileField::Created,
                    FileField::Modified,
                    FileField::Added,
                ]
                .map(|f| (f, t(fields::label(Field::File(f)))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "field", Key::ParamField),
                    file.field,
                    options,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::File(p)) if p.field != v => {
                            p.field = v;
                            let date = matches!(
                                v,
                                FileField::Created | FileField::Modified | FileField::Added
                            );
                            p.format = date
                                .then(|| p.format.take().unwrap_or_else(|| DEFAULT_FORMAT.into()));
                            p.size_unit = (v == FileField::Size)
                                .then_some(p.size_unit.unwrap_or(SizeUnit::Auto));
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if let Some(format) = &file.format {
                    out.push(self.format_field(
                        Param(id, "format", Key::ParamFormat),
                        format,
                        format_set,
                        window,
                        cx,
                    ));
                }
                if file.field == FileField::Size {
                    let units = [
                        SizeUnit::Auto,
                        SizeUnit::B,
                        SizeUnit::KB,
                        SizeUnit::MB,
                        SizeUnit::GB,
                    ]
                    .map(|u| (u, summary::size_unit(u, language).to_owned()))
                    .to_vec();
                    out.push(self.choice(
                        Param(id, "unit", Key::ParamUnit),
                        file.size_unit.unwrap_or(SizeUnit::Auto),
                        units,
                        |rules, id, v| match rules.part_mut(id) {
                            Some(PartKind::File(p)) if p.size_unit != Some(v) => {
                                p.size_unit = Some(v);
                                true
                            }
                            _ => false,
                        },
                        cx,
                    ));
                }
                out.push(fallback(self, &file.fallback, window, cx));
            }
            PartKind::SmartExtract(smart) => {
                let patterns = [
                    SmartPattern::Date,
                    SmartPattern::Episode,
                    SmartPattern::Track,
                    SmartPattern::Version,
                    SmartPattern::Resolution,
                    SmartPattern::Counter,
                    SmartPattern::Year,
                    SmartPattern::Custom,
                ]
                .map(|s| (s, t(summary::smart_pattern(s))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "pattern", Key::ParamPattern),
                    smart.pattern,
                    patterns,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::SmartExtract(p)) if p.pattern != v => {
                            p.pattern = v;
                            if v == SmartPattern::Custom && p.regex.is_none() {
                                p.regex = Some(String::new());
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if smart.pattern == SmartPattern::Custom {
                    out.push(self.mono_field(
                        Param(id, "regex", Key::ParamRegex),
                        smart.regex.as_deref().unwrap_or_default(),
                        Set::Part(|kind, v| {
                            if let PartKind::SmartExtract(p) = kind {
                                p.regex = Some(v.into());
                            }
                        }),
                        window,
                        cx,
                    ));
                }
                let edges = [Edge::First, Edge::Last]
                    .map(|e| (e, t(summary::edge(e))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "occurrence", Key::ParamOccurrence),
                    smart.occurrence,
                    edges,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::SmartExtract(p)) if p.occurrence != v => {
                            p.occurrence = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(fallback(self, &smart.fallback, window, cx));
                if let Some((count, total)) = self.matches {
                    let p = theme::tokens(cx).p;
                    out.push(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(if count < total { p.warning } else { p.muted })
                            .child(language.fill(
                                Key::MatchesCount,
                                &[
                                    ("count", &language.number(count as u64)),
                                    ("total", &language.number(total as u64)),
                                ],
                            ))
                            .into_any_element(),
                    );
                }
                out.push(self.render_pick(id, window, cx));
            }
            PartKind::Hash(hash) => {
                let algorithms = [
                    HashAlgorithm::Md5,
                    HashAlgorithm::Sha1,
                    HashAlgorithm::Sha256,
                    HashAlgorithm::Sha512,
                    HashAlgorithm::Crc32,
                ]
                .map(|a| (a, t(summary::algorithm(a))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "algorithm", Key::ParamAlgorithm),
                    hash.algorithm,
                    algorithms,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Hash(p)) if p.algorithm != v => {
                            p.algorithm = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(self.number_field(
                    Param(id, "length", Key::ParamLength),
                    hash.length.map(|n| n.to_string()),
                    Some(Key::PlaceholderAll),
                    Set::Part(|kind, v| {
                        if let PartKind::Hash(p) = kind {
                            p.length = optional(v, p.length);
                        }
                    }),
                    window,
                    cx,
                ));
                let cases = [HexCase::Lower, HexCase::Upper]
                    .map(|c| (c, t(summary::hex_case(c))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "case", Key::ParamLetters),
                    hash.case,
                    cases,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Hash(p)) if p.case != v => {
                            p.case = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(fallback(self, &hash.fallback, window, cx));
            }
            PartKind::PathComponent(path) => {
                out.push(self.switch(
                    Param(id, "relative", Key::ParamRelative),
                    path.relative,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::PathComponent(p)) if p.relative != v => {
                            p.relative = v;
                            if !v && p.level.is_none() {
                                p.level = Some(1);
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if path.relative {
                    out.push(
                        self.text_field(
                            Param(id, "separator", Key::ParamSeparator),
                            path.separator
                                .as_deref()
                                .unwrap_or(namechanger_core::compose::DEFAULT_PATH_SEPARATOR),
                            Set::Part(|kind, v| {
                                if let PartKind::PathComponent(p) = kind {
                                    p.separator = Some(v.into());
                                }
                            }),
                            window,
                            cx,
                        ),
                    );
                } else {
                    out.push(self.number_field(
                        Param(id, "level", Key::ParamLevel),
                        path.level.map(|n| n.to_string()),
                        None,
                        Set::Part(|kind, v| {
                            if let PartKind::PathComponent(p) = kind {
                                p.level = optional(v, p.level);
                            }
                        }),
                        window,
                        cx,
                    ));
                }
                out.push(fallback(self, &path.fallback, window, cx));
            }
            PartKind::Extension(ext) => {
                let modes = [
                    ExtensionMode::Keep,
                    ExtensionMode::Set,
                    ExtensionMode::Remove,
                ]
                .map(|m| (m, t(summary::extension_mode(m))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "mode", Key::ParamMode),
                    ext.mode,
                    modes,
                    |rules, id, v| match rules.part_mut(id) {
                        Some(PartKind::Extension(p)) if p.mode != v => {
                            p.mode = v;
                            if v == ExtensionMode::Set && p.text.is_none() {
                                p.text = Some(String::new());
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if ext.mode == ExtensionMode::Set {
                    out.push(self.text_field(
                        Param(id, "text", Key::ParamText),
                        ext.text.as_deref().unwrap_or_default(),
                        Set::Part(|kind, v| {
                            if let PartKind::Extension(p) = kind {
                                p.text = Some(v.into());
                            }
                        }),
                        window,
                        cx,
                    ));
                }
            }
        }
    }

    fn change_fields(
        &mut self,
        id: RowId,
        change: &ChangeKind,
        language: Language,
        out: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = |key| language.text(key).to_owned();
        match change {
            ChangeKind::FindReplace(find) => {
                out.push(self.text_field(
                    Param(id, "find", Key::ParamFind),
                    &find.find,
                    Set::Change(|kind, v| {
                        if let ChangeKind::FindReplace(c) = kind {
                            c.find = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
                out.push(self.text_field(
                    Param(id, "replace", Key::ParamReplace),
                    &find.replace,
                    Set::Change(|kind, v| {
                        if let ChangeKind::FindReplace(c) = kind {
                            c.replace = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
                let occurrences = [Occurrence::All, Occurrence::First, Occurrence::Last]
                    .map(|o| (o, t(summary::occurrence(o))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "occurrence", Key::ParamOccurrence),
                    find.occurrence,
                    occurrences,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::FindReplace(c)) if c.occurrence != v => {
                            c.occurrence = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(self.switch(
                    Param(id, "case", Key::ParamCaseSensitive),
                    find.case_sensitive,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::FindReplace(c)) if c.case_sensitive != v => {
                            c.case_sensitive = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
            }
            ChangeKind::Regex(regex) => {
                out.push(self.mono_field(
                    Param(id, "pattern", Key::ParamPattern),
                    &regex.pattern,
                    Set::Change(|kind, v| {
                        if let ChangeKind::Regex(c) = kind {
                            c.pattern = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
                out.push(self.mono_field(
                    Param(id, "replace", Key::ParamReplace),
                    &regex.replace,
                    Set::Change(|kind, v| {
                        if let ChangeKind::Regex(c) = kind {
                            c.replace = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
                out.push(self.switch(
                    Param(id, "case", Key::ParamCaseSensitive),
                    regex.case_sensitive,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Regex(c)) if c.case_sensitive != v => {
                            c.case_sensitive = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
            }
            ChangeKind::Insert(insert) => {
                out.push(self.text_field(
                    Param(id, "text", Key::ParamText),
                    &insert.text,
                    Set::Change(|kind, v| {
                        if let ChangeKind::Insert(c) = kind {
                            c.text = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
                let places = [
                    InsertAt::Start,
                    InsertAt::End,
                    InsertAt::Index,
                    InsertAt::Before,
                    InsertAt::After,
                ]
                .map(|a| (a, t(summary::insert_at(a))))
                .to_vec();
                out.push(self.choice(
                    Param(id, "at", Key::ParamAt),
                    insert.at,
                    places,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Insert(c)) if c.at != v => {
                            c.at = v;
                            match v {
                                InsertAt::Index if c.index.is_none() => c.index = Some(0),
                                InsertAt::Before | InsertAt::After if c.match_text.is_none() => {
                                    c.match_text = Some(String::new());
                                }
                                _ => {}
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                match insert.at {
                    InsertAt::Index => out.push(self.number_field(
                        Param(id, "index", Key::ParamIndex),
                        insert.index.map(|n| n.to_string()),
                        None,
                        Set::Change(|kind, v| {
                            if let ChangeKind::Insert(c) = kind {
                                c.index = optional(v, c.index);
                            }
                        }),
                        window,
                        cx,
                    )),
                    InsertAt::Before | InsertAt::After => out.push(self.text_field(
                        Param(id, "match", Key::ParamMatch),
                        insert.match_text.as_deref().unwrap_or_default(),
                        Set::Change(|kind, v| {
                            if let ChangeKind::Insert(c) = kind {
                                c.match_text = Some(v.into());
                            }
                        }),
                        window,
                        cx,
                    )),
                    InsertAt::Start | InsertAt::End => {}
                }
            }
            ChangeKind::Move(movement) => {
                let selects = [MoveSelect::Match, MoveSelect::Range, MoveSelect::Regex]
                    .map(|s| (s, t(summary::move_select(s))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "select", Key::ParamSelect),
                    movement.select,
                    selects,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Move(c)) if c.select != v => {
                            c.select = v;
                            match v {
                                MoveSelect::Range if c.length.is_none() => c.length = Some(1),
                                MoveSelect::Match if c.match_text.is_none() => {
                                    c.match_text = Some(String::new())
                                }
                                MoveSelect::Regex if c.pattern.is_none() => {
                                    c.pattern = Some(String::new())
                                }
                                _ => {}
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                match movement.select {
                    MoveSelect::Range => {
                        out.push(self.number_field(
                            Param(id, "from", Key::ParamFrom),
                            movement.from.map(|n| n.to_string()),
                            Some(Key::OptStart),
                            Set::Change(|kind, v| {
                                if let ChangeKind::Move(c) = kind {
                                    c.from = optional(v, c.from);
                                }
                            }),
                            window,
                            cx,
                        ));
                        out.push(self.number_field(
                            Param(id, "length", Key::ParamLength),
                            movement.length.map(|n| n.to_string()),
                            None,
                            Set::Change(|kind, v| {
                                if let ChangeKind::Move(c) = kind {
                                    c.length = optional(v, c.length);
                                }
                            }),
                            window,
                            cx,
                        ));
                    }
                    MoveSelect::Match => out.push(self.text_field(
                        Param(id, "match", Key::ParamMatch),
                        movement.match_text.as_deref().unwrap_or_default(),
                        Set::Change(|kind, v| {
                            if let ChangeKind::Move(c) = kind {
                                c.match_text = Some(v.into());
                            }
                        }),
                        window,
                        cx,
                    )),
                    MoveSelect::Regex => out.push(self.mono_field(
                        Param(id, "pattern", Key::ParamPattern),
                        movement.pattern.as_deref().unwrap_or_default(),
                        Set::Change(|kind, v| {
                            if let ChangeKind::Move(c) = kind {
                                c.pattern = Some(v.into());
                            }
                        }),
                        window,
                        cx,
                    )),
                }
                let targets = [MoveTo::Start, MoveTo::End, MoveTo::Index]
                    .map(|m| (m, t(summary::move_to(m))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "to", Key::ParamTo),
                    movement.to,
                    targets,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Move(c)) if c.to != v => {
                            c.to = v;
                            if v == MoveTo::Index && c.index.is_none() {
                                c.index = Some(0);
                            }
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                if movement.to == MoveTo::Index {
                    out.push(self.number_field(
                        Param(id, "index", Key::ParamIndex),
                        movement.index.map(|n| n.to_string()),
                        None,
                        Set::Change(|kind, v| {
                            if let ChangeKind::Move(c) = kind {
                                c.index = optional(v, c.index);
                            }
                        }),
                        window,
                        cx,
                    ));
                }
            }
            ChangeKind::Transform(transform) => {
                let cases = [TextCase::Lower, TextCase::Upper, TextCase::Capitalize]
                    .map(|c| (c, t(summary::text_case(c))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "case", Key::ParamLetters),
                    transform.case,
                    cases,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Transform(c)) if c.case != v => {
                            c.case = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
            }
            ChangeKind::Truncate(truncate) => {
                let edges = [Edge::First, Edge::Last]
                    .map(|e| (e, t(summary::edge(e))))
                    .to_vec();
                out.push(self.choice(
                    Param(id, "keep", Key::ParamKeep),
                    truncate.keep,
                    edges,
                    |rules, id, v| match rules.change_mut(id) {
                        Some(ChangeKind::Truncate(c)) if c.keep != v => {
                            c.keep = v;
                            true
                        }
                        _ => false,
                    },
                    cx,
                ));
                out.push(self.number_field(
                    Param(id, "length", Key::ParamLength),
                    Some(truncate.length.to_string()),
                    None,
                    Set::Change(|kind, v| {
                        if let (ChangeKind::Truncate(c), Some(n)) = (kind, number(v)) {
                            c.length = n;
                        }
                    }),
                    window,
                    cx,
                ));
            }
            ChangeKind::RemoveCharacters(remove) => {
                type Flag = fn(&mut namechanger_core::rules::RemoveCharacters) -> &mut bool;
                let switches: [(&'static str, Key, bool, Flag); 4] = [
                    ("accents", Key::RemoveAccents, remove.accents, |r| {
                        &mut r.accents
                    }),
                    ("brackets", Key::RemoveBrackets, remove.brackets, |r| {
                        &mut r.brackets
                    }),
                    (
                        "punctuation",
                        Key::RemovePunctuation,
                        remove.punctuation,
                        |r| &mut r.punctuation,
                    ),
                    ("spaces", Key::RemoveSpaces, remove.spaces, |r| {
                        &mut r.spaces
                    }),
                ];
                let entity = cx.entity().downgrade();
                let mut row = Vec::new();
                for (key, label, checked, flag) in switches {
                    let entity = entity.clone();
                    row.push(
                        Switch::new(SharedString::from(format!("remove-{id}-{key}")))
                            .checked(checked)
                            .label(language.text(label))
                            .on_click(move |checked, _, cx| {
                                let checked = *checked;
                                let _ = entity.update(cx, |this, cx| {
                                    this.edit(
                                        None,
                                        |rules| match rules.change_mut(id) {
                                            Some(ChangeKind::RemoveCharacters(c)) => {
                                                *flag(c) = checked;
                                                true
                                            }
                                            _ => false,
                                        },
                                        cx,
                                    );
                                });
                            })
                            .into_any_element(),
                    );
                }
                out.push(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_2()
                        .children(row)
                        .into_any_element(),
                );
                if remove.brackets {
                    out.push(self.switch(
                        Param(id, "content", Key::RemoveBracketsContent),
                        remove.brackets_content,
                        |rules, id, v| match rules.change_mut(id) {
                            Some(ChangeKind::RemoveCharacters(c)) if c.brackets_content != v => {
                                c.brackets_content = v;
                                true
                            }
                            _ => false,
                        },
                        cx,
                    ));
                }
            }
            ChangeKind::Date(date) => {
                out.push(self.render_formats(id, &date.from, cx));
                out.push(self.format_field(
                    Param(id, "to", Key::ParamNewFormat),
                    &date.to,
                    Set::Change(|kind, v| {
                        if let ChangeKind::Date(c) = kind {
                            c.to = v.into();
                        }
                    }),
                    window,
                    cx,
                ));
            }
            ChangeKind::MakeUnique => {}
        }
    }

    /// The formats Reformat Date reads, the scan button and what the scan found.
    fn render_formats(&self, id: RowId, from: &[String], cx: &mut Context<Self>) -> AnyElement {
        let p = theme::tokens(cx).p;
        let language = self.language(cx);
        let chip =
            |format: &str, on: bool, files: Option<usize>, index: usize, cx: &mut Context<Self>| {
                let format_owned = format.to_owned();
                Button::new(SharedString::from(format!("format-{id}-{index}-{format}")))
                    .outline()
                    .small()
                    .selected(on)
                    .icon(Icon::empty().path(theme::icon(if on { "check" } else { "plus" })))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_color(p.text).child(format.to_owned()))
                            .children(files.map(|files| {
                                div().text_color(p.muted).child(language.count(
                                    Key::FilesOne,
                                    Key::FilesOther,
                                    files,
                                ))
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let format = format_owned.clone();
                        this.edit(
                            None,
                            |rules| match rules.change_mut(id) {
                                Some(ChangeKind::Date(c)) => {
                                    if let Some(at) = c.from.iter().position(|f| *f == format) {
                                        c.from.remove(at);
                                    } else {
                                        c.from.push(format);
                                    }
                                    true
                                }
                                _ => false,
                            },
                            cx,
                        );
                    }))
            };
        let mut chips: Vec<AnyElement> = Vec::new();
        let scan = self
            .scan
            .as_ref()
            .filter(|(row, _)| *row == id)
            .map(|(_, scan)| scan);
        let mut listed: Vec<&str> = Vec::new();
        if let Some(scan) = scan {
            for (index, found) in scan.found.iter().enumerate() {
                listed.push(found.format);
                let on = from.iter().any(|f| f == found.format);
                chips.push(chip(found.format, on, Some(found.files), index, cx).into_any_element());
            }
        }
        for (index, format) in from.iter().enumerate() {
            if !listed.contains(&format.as_str()) {
                chips.push(chip(format, true, None, 100 + index, cx).into_any_element());
            }
        }
        let ambiguous: Vec<AnyElement> = scan
            .map(|scan| {
                scan.ambiguous
                    .iter()
                    .enumerate()
                    .map(|(index, pair)| {
                        let a = from.iter().any(|f| f == pair.day_first);
                        let b = from.iter().any(|f| f == pair.month_first);
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_size(TEXT_SM).text_color(p.warning).child(
                                language.fill(
                                    Key::ScanAmbiguous,
                                    &[("count", &language.number(pair.files as u64))],
                                ),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .child(chip(pair.day_first, a, None, 200 + index * 2, cx))
                                    .child(chip(pair.month_first, b, None, 201 + index * 2, cx)),
                            )
                            .into_any_element()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let nothing = scan
            .filter(|scan| scan.found.is_empty() && scan.ambiguous.is_empty())
            .map(|_| {
                div()
                    .text_size(TEXT_SM)
                    .text_color(p.muted)
                    .child(language.text(Key::ScanNone))
            });
        let scan_button = Button::new(("scan", id))
            .ghost()
            .small()
            .icon(Icon::empty().path(theme::icon("search")))
            .label(language.text(Key::ScanButton))
            .on_click(cx.listener(move |this, _, _, cx| this.run_scan(id, cx)));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(p.muted)
                    .child(language.text(Key::ParamReadAs)),
            )
            .child(div().flex().flex_wrap().gap_1().children(chips))
            .children(ambiguous)
            .children(nothing)
            // On its own line, so the longest translation never crowds the label.
            .child(div().flex().child(scan_button))
            .into_any_element()
    }
}

/// A field with its label above it.
fn labelled(label: Key, control: impl IntoElement, cx: &App) -> AnyElement {
    let p = theme::tokens(cx).p;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(p.muted)
                .child(crate::i18n::t(cx, label)),
        )
        .child(control)
        .into_any_element()
}

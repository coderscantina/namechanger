//! The filter chips under the file list toolbar: kind, size, a name pattern and the EXIF date
//! taken, each a removable chip with its fields inline. They compose with AND, together with
//! the name filter field in the toolbar. The Filter button's menu adds them.
//!
//! The bar parses what is typed and tells the window the conditions that hold; a field that
//! does not parse turns its chip's border to the danger tone and leaves its condition out.

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, Subscription, Window, actions, div,
    prelude::*, px, svg,
};
use gpui_component::Sizable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu;
use jiff::civil;
use jiff::tz::TimeZone;
use namechanger_fs::{Condition, Kind};
use regex::Regex;

use crate::i18n::{self, Key};
use crate::theme::{self, ICON_SM, RADIUS, TEXT_SM};

actions!(
    filters,
    [
        KindImages,
        KindAudio,
        KindVideo,
        KindDocuments,
        KindFolders,
        KindOther,
        AddSize,
        AddPattern,
        AddTaken,
        ClearFilters,
    ]
);

/// The kinds in menu order, with their names and the action that toggles each.
pub const KINDS: [(Kind, Key); 6] = [
    (Kind::Image, Key::KindImages),
    (Kind::Audio, Key::KindAudio),
    (Kind::Video, Key::KindVideo),
    (Kind::Document, Key::KindDocuments),
    (Kind::Folder, Key::KindFolders),
    (Kind::Other, Key::KindOther),
];

pub fn kind_action(kind: Kind) -> Box<dyn gpui::Action> {
    match kind {
        Kind::Image => Box::new(KindImages),
        Kind::Audio => Box::new(KindAudio),
        Kind::Video => Box::new(KindVideo),
        Kind::Document => Box::new(KindDocuments),
        Kind::Folder => Box::new(KindFolders),
        Kind::Other => Box::new(KindOther),
    }
}

pub enum FilterEvent {
    /// The conditions that hold now, besides the name filter.
    Changed(Vec<Condition>),
    /// A chip was removed, perhaps with the field that had the focus.
    Removed,
}

impl EventEmitter<FilterEvent> for FilterBar {}

/// A chip with one or two fields.
struct Fields {
    first: Entity<InputState>,
    second: Option<Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(Default)]
pub struct FilterBar {
    /// The kinds the kind chip keeps; empty means no kind chip.
    kinds: Vec<Kind>,
    size: Option<Fields>,
    pattern: Option<Fields>,
    taken: Option<Fields>,
}

/// What a chip's fields parse to: a condition, nothing yet (all empty), or a typo.
enum Parsed {
    Condition(Condition),
    Empty,
    Invalid,
}

impl FilterBar {
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
            && self.size.is_none()
            && self.pattern.is_none()
            && self.taken.is_none()
    }

    pub fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn toggle_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(at) = self.kinds.iter().position(|other| *other == kind) {
            self.kinds.remove(at);
        } else {
            self.kinds.push(kind);
            self.kinds
                .sort_by_key(|kind| KINDS.iter().position(|(other, _)| other == kind));
        }
        self.changed(cx);
    }

    pub fn add_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.size.is_none() {
            self.size = Some(self.fields(Key::FilterMin, Some(Key::FilterMax), window, cx));
        }
        Self::focus(self.size.as_ref(), window, cx);
    }

    pub fn add_pattern(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pattern.is_none() {
            self.pattern = Some(self.fields(Key::FilterPatternPlaceholder, None, window, cx));
        }
        Self::focus(self.pattern.as_ref(), window, cx);
    }

    pub fn add_taken(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.taken.is_none() {
            self.taken = Some(self.fields(
                Key::FilterDatePlaceholder,
                Some(Key::FilterDatePlaceholder),
                window,
                cx,
            ));
        }
        Self::focus(self.taken.as_ref(), window, cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        *self = Self::default();
        self.changed(cx);
        cx.emit(FilterEvent::Removed);
    }

    fn focus(fields: Option<&Fields>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(fields) = fields {
            fields.first.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn fields(
        &mut self,
        first: Key,
        second: Option<Key>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Fields {
        let language = i18n::language(cx);
        let mut subscriptions = Vec::new();
        let mut input = |key: Key, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(language.text(key)));
            subscriptions.push(cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    this.changed(cx);
                }
            }));
            input
        };
        let first = input(first, cx);
        let second = second.map(|key| input(key, cx));
        Fields {
            first,
            second,
            _subscriptions: subscriptions,
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let conditions = self.conditions(cx);
        cx.emit(FilterEvent::Changed(conditions));
        cx.notify();
    }

    /// Every condition the chips hold that parses.
    pub fn conditions(&self, cx: &App) -> Vec<Condition> {
        let mut conditions = Vec::new();
        if !self.kinds.is_empty() {
            conditions.push(Condition::Kind(self.kinds.clone()));
        }
        for parsed in [
            self.parse_size(cx),
            self.parse_pattern(cx),
            self.parse_taken(cx),
        ] {
            if let Parsed::Condition(condition) = parsed {
                conditions.push(condition);
            }
        }
        conditions
    }

    fn texts(fields: &Fields, cx: &App) -> (String, String) {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        (
            read(&fields.first),
            fields.second.as_ref().map(read).unwrap_or_default(),
        )
    }

    fn parse_size(&self, cx: &App) -> Parsed {
        let Some(fields) = &self.size else {
            return Parsed::Empty;
        };
        let (min, max) = Self::texts(fields, cx);
        match (optional(&min, parse_size), optional(&max, parse_size)) {
            (Some(min), Some(max)) if min.is_some() || max.is_some() => {
                Parsed::Condition(Condition::Size { min, max })
            }
            (Some(_), Some(_)) => Parsed::Empty,
            _ => Parsed::Invalid,
        }
    }

    fn parse_pattern(&self, cx: &App) -> Parsed {
        let Some(fields) = &self.pattern else {
            return Parsed::Empty;
        };
        let (pattern, _) = Self::texts(fields, cx);
        if pattern.is_empty() {
            return Parsed::Empty;
        }
        match Regex::new(&pattern) {
            Ok(regex) => Parsed::Condition(Condition::Regex(regex)),
            Err(_) => Parsed::Invalid,
        }
    }

    fn parse_taken(&self, cx: &App) -> Parsed {
        let Some(fields) = &self.taken else {
            return Parsed::Empty;
        };
        let (from, until) = Self::texts(fields, cx);
        let from = optional(&from, |text| parse_day(text, false));
        let until = optional(&until, |text| parse_day(text, true));
        match (from, until) {
            (Some(from), Some(until)) if from.is_some() || until.is_some() => {
                Parsed::Condition(Condition::Taken { from, until })
            }
            (Some(_), Some(_)) => Parsed::Empty,
            _ => Parsed::Invalid,
        }
    }

    /// The inline fields of a chip, with the word between two of them.
    fn field_row(fields: &Fields, between: Option<Key>, mono: bool, cx: &App) -> Vec<AnyElement> {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let field = |input: &Entity<InputState>| {
            div()
                .w(px(96.))
                .when(mono, |field| field.font_family(theme::MONO))
                .child(Input::new(input).xsmall().appearance(false))
                .into_any_element()
        };
        let mut row = vec![field(&fields.first)];
        if let Some(key) = between {
            row.push(
                div()
                    .flex_none()
                    .text_color(p.muted)
                    .child(language.text(key))
                    .into_any_element(),
            );
        }
        row.extend(fields.second.as_ref().map(field));
        row
    }

    fn render_chip(
        &self,
        id: &'static str,
        label: String,
        body: Vec<AnyElement>,
        invalid: bool,
        remove: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let border = if invalid { p.danger } else { p.rule };
        div()
            .h(px(28.))
            .pl_2p5()
            .pr_0p5()
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .rounded(RADIUS)
            .border_1()
            .border_color(border)
            .bg(p.raised)
            .text_size(TEXT_SM)
            .child(div().flex_none().text_color(p.muted).child(label))
            .children(body)
            .child(
                Button::new(id)
                    .ghost()
                    .xsmall()
                    .icon(gpui_component::Icon::empty().path(theme::icon("close")))
                    .tooltip(language.text(Key::FilterRemove))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        remove(this, cx);
                        this.changed(cx);
                        cx.emit(FilterEvent::Removed);
                    })),
            )
    }

    /// What the control socket reports: one line per chip.
    pub fn control_chips(&self, cx: &App) -> Vec<String> {
        let mut chips = Vec::new();
        if !self.kinds.is_empty() {
            chips.push(format!("kind {:?}", self.kinds));
        }
        for (name, fields) in [
            ("size", &self.size),
            ("pattern", &self.pattern),
            ("taken", &self.taken),
        ] {
            if let Some(fields) = fields {
                let (first, second) = Self::texts(fields, cx);
                chips.push(format!("{name} {first:?} {second:?}"));
            }
        }
        chips
    }
}

/// `Some(None)` for an empty field, `Some(Some(value))` when it parses, `None` for a typo.
fn optional<T>(text: &str, parse: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    if text.is_empty() {
        Some(None)
    } else {
        parse(text).map(Some)
    }
}

/// `500`, `10 KB`, `1.5MB`: decimal units, as the CLI reads them.
pub fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number.replace(',', ".").parse().ok()?;
    let factor = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    Some((number * factor).round() as u64)
}

/// A day as `2024-09-01`, at the start of that day in the system zone, or the start of the
/// next day for the end of a range, so the range includes the day typed.
pub fn parse_day(text: &str, end: bool) -> Option<jiff::Timestamp> {
    let date: civil::Date = text.trim().parse().ok()?;
    let date = if end { date.tomorrow().ok()? } else { date };
    TimeZone::system()
        .to_timestamp(date.to_datetime(civil::Time::midnight()))
        .ok()
}

impl Render for FilterBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let mut chips = Vec::new();
        if !self.kinds.is_empty() {
            let names: Vec<&str> = self
                .kinds
                .iter()
                .filter_map(|kind| KINDS.iter().find(|(other, _)| other == kind))
                .map(|(_, key)| language.text(*key))
                .collect();
            let label = language.fill(Key::FilterKindChip, &[("kinds", &names.join(", "))]);
            let kinds = self.kinds.clone();
            let menu = Button::new("kind-menu")
                .ghost()
                .xsmall()
                .icon(gpui_component::Icon::empty().path(theme::icon("chevron-down")))
                .tooltip(language.text(Key::FilterKind))
                .dropdown_menu(move |menu, _, _| {
                    KINDS.iter().fold(menu, |menu, (kind, key)| {
                        menu.menu_with_check(
                            language.text(*key),
                            kinds.contains(kind),
                            kind_action(*kind),
                        )
                    })
                })
                .into_any_element();
            chips.push(
                self.render_chip(
                    "remove-kind",
                    label,
                    vec![menu],
                    false,
                    |this, _| this.kinds.clear(),
                    cx,
                )
                .into_any_element(),
            );
        }
        if let Some(fields) = &self.size {
            let invalid = matches!(self.parse_size(cx), Parsed::Invalid);
            let label = language.text(Key::FilterSize).to_owned();
            chips.push(
                self.render_chip(
                    "remove-size",
                    label,
                    Self::field_row(fields, Some(Key::FilterTo), false, cx),
                    invalid,
                    |this, _| this.size = None,
                    cx,
                )
                .into_any_element(),
            );
        }
        if let Some(fields) = &self.pattern {
            let invalid = matches!(self.parse_pattern(cx), Parsed::Invalid);
            let label = language.text(Key::FilterPattern).to_owned();
            chips.push(
                self.render_chip(
                    "remove-pattern",
                    label,
                    Self::field_row(fields, None, true, cx),
                    invalid,
                    |this, _| this.pattern = None,
                    cx,
                )
                .into_any_element(),
            );
        }
        if let Some(fields) = &self.taken {
            let invalid = matches!(self.parse_taken(cx), Parsed::Invalid);
            let label = language.text(Key::FilterTaken).to_owned();
            chips.push(
                self.render_chip(
                    "remove-taken",
                    label,
                    Self::field_row(fields, Some(Key::FilterTo), false, cx),
                    invalid,
                    |this, _| this.taken = None,
                    cx,
                )
                .into_any_element(),
            );
        }
        div()
            .id("filter-bar")
            .flex_none()
            .px_3()
            .py_1p5()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .border_b_1()
            .border_color(p.hairline)
            .child(
                svg()
                    .path(theme::icon("filter"))
                    .size(ICON_SM)
                    .text_color(p.muted),
            )
            .children(chips)
            .child(
                Button::new("clear-filters")
                    .ghost()
                    .xsmall()
                    .label(language.text(Key::FilterClear))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear(cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_the_cli() {
        assert_eq!(parse_size("500"), Some(500));
        assert_eq!(parse_size("10 KB"), Some(10_000));
        assert_eq!(parse_size("1,5mb"), Some(1_500_000));
        assert_eq!(parse_size("ten"), None);
        assert_eq!(parse_size("3 parsecs"), None);
    }

    #[test]
    fn day_ranges_include_the_last_day() {
        let from = parse_day("2024-09-01", false).expect("date");
        let until = parse_day("2024-09-01", true).expect("date");
        assert_eq!(until.duration_since(from).as_hours(), 24);
        assert!(parse_day("1.9.2024", false).is_none());
    }
}

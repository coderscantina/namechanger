//! The sheets over the window, each a card on a 45 % black scrim: Settings (appearance,
//! language, accent, double extensions), History (past renames by day, with Undo and Redo)
//! and the recovery prompt for an interrupted rename.

use gpui::{AnyElement, ClickEvent, Context, FocusHandle, FontWeight, Rgba, div, prelude::*, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::{Disableable, Icon, Selectable, Sizable};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::DateFormat;
use namechanger_fs::{Entry, EntryKind, EntryState};

use super::{
    CloseSheet, LanguageEnglish, LanguageGerman, LanguageSystem, RecoverFinish, RecoverRollback,
    SHEET, Sheet, ThemeDark, ThemeLight, ThemeSystem, Workspace, accent_action,
};
use crate::i18n::{self, Key, Language};
use crate::settings::{LanguageChoice, ThemeChoice};
use crate::theme::{self, ACCENTS, RADIUS, TEXT_SM};

const SCRIM: Rgba = Rgba {
    r: 0.,
    g: 0.,
    b: 0.,
    a: 0.45,
};

impl Workspace {
    pub(super) fn render_sheet(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (sheet, focus) = self.sheet.as_ref()?;
        let (width, body) = match sheet {
            Sheet::Settings => (px(440.), self.render_settings(cx)),
            Sheet::History(entries) => (px(560.), self.render_history(entries, cx)),
            Sheet::Recovery(entries) => (px(460.), self.render_recovery(entries, cx)),
        };
        Some(self.sheet_card(focus, width, body, cx).into_any_element())
    }

    fn sheet_card(
        &self,
        focus: &FocusHandle,
        width: gpui::Pixels,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = theme::tokens(cx).p;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(SCRIM)
            .occlude()
            .child(
                div()
                    .key_context(SHEET)
                    .track_focus(focus)
                    .on_action(cx.listener(|this, _: &CloseSheet, window, cx| {
                        this.close_sheet(window, cx);
                    }))
                    .w(width)
                    .max_w(px(960.) - px(32.))
                    .max_h(px(600.) - px(48.))
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .bg(p.overlay)
                    .border_1()
                    .border_color(p.hairline)
                    .rounded(RADIUS)
                    .shadow_lg()
                    .child(body),
            )
    }

    fn sheet_title(
        &self,
        title: Key,
        closable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let language = i18n::language(cx);
        div()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .text_size(px(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(language.text(title)),
            )
            .when(closable, |row| {
                row.child(
                    Button::new("close-sheet")
                        .ghost()
                        .icon(Icon::empty().path(theme::icon("close")))
                        .tooltip_with_action(language.text(Key::Close), &CloseSheet, Some(SHEET))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_sheet(window, cx);
                        })),
                )
            })
    }

    // Settings

    fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let settings = &self.settings;
        let naming = &settings.naming;
        let section = |title: Key, body: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.muted)
                        .child(language.text(title)),
                )
                .child(body)
        };
        // The chosen option is the strongest ink on the `chosen` tint, the others are muted.
        let choices = |options: Vec<(Button, bool)>| {
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(options.into_iter().map(|(button, selected)| {
                    div()
                        .rounded(px(6.))
                        .when(selected, |option| option.bg(p.chosen))
                        .child(button.selected(selected))
                }))
                .into_any_element()
        };
        let choice = |id: &'static str, key: Key, selected: bool, action: Box<dyn gpui::Action>| {
            (
                Button::new(id)
                    .ghost()
                    .child(
                        div()
                            .text_color(if selected { p.text } else { p.muted })
                            .child(language.text(key)),
                    )
                    .on_click(move |_, window, cx| {
                        window.dispatch_action(action.boxed_clone(), cx)
                    }),
                selected,
            )
        };
        let themes = vec![
            choice(
                "theme-system",
                Key::ChoiceSystem,
                settings.theme == ThemeChoice::System,
                Box::new(ThemeSystem),
            ),
            choice(
                "theme-dark",
                Key::ThemeDark,
                settings.theme == ThemeChoice::Dark,
                Box::new(ThemeDark),
            ),
            choice(
                "theme-light",
                Key::ThemeLight,
                settings.theme == ThemeChoice::Light,
                Box::new(ThemeLight),
            ),
        ];
        let languages = vec![
            choice(
                "language-system",
                Key::ChoiceSystem,
                settings.language == LanguageChoice::System,
                Box::new(LanguageSystem),
            ),
            choice(
                "language-en",
                Key::LanguageEn,
                settings.language == LanguageChoice::En,
                Box::new(LanguageEnglish),
            ),
            choice(
                "language-de",
                Key::LanguageDe,
                settings.language == LanguageChoice::De,
                Box::new(LanguageGerman),
            ),
        ];
        let dark = theme::tokens(cx).dark;
        let accents = ACCENTS
            .iter()
            .map(|accent| {
                let fill = if dark { accent.dark } else { accent.light };
                let selected = settings.accent == accent.id;
                let button = Button::new(("accent", accent.id as usize))
                    .ghost()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(if selected { p.text } else { p.muted })
                            .child(div().size(px(12.)).rounded(px(3.)).bg(fill))
                            .child(language.text(accent.name)),
                    )
                    .on_click({
                        let action = accent_action(accent.id);
                        move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
                    });
                (button, selected)
            })
            .collect();
        let extensions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .children(
                naming
                    .double_extensions
                    .iter()
                    .enumerate()
                    .map(|(at, extension)| {
                        let extension = extension.clone();
                        div()
                            .h(px(28.))
                            .pl_2p5()
                            .pr_0p5()
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded(RADIUS)
                            .border_1()
                            .border_color(p.rule)
                            .bg(p.raised)
                            .child(format!(".{extension}"))
                            .child(
                                Button::new(("remove-extension", at))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::empty().path(theme::icon("close")))
                                    .tooltip(language.text(Key::TipRemoveExtension))
                                    .on_click(cx.listener(
                                        move |this, _: &ClickEvent, window, cx| {
                                            let extension = extension.clone();
                                            this.change_settings(
                                                |s| {
                                                    s.naming
                                                        .double_extensions
                                                        .retain(|other| *other != extension)
                                                },
                                                window,
                                                cx,
                                            );
                                        },
                                    )),
                            )
                    }),
            )
            .child(
                div()
                    .w(px(180.))
                    .child(Input::new(&self.extension_input).small()),
            );
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.sheet_title(Key::SettingsTitle, true, cx))
            .child(section(Key::SettingsTheme, choices(themes)))
            .child(section(Key::SettingsLanguage, choices(languages)))
            .child(section(Key::SettingsAccent, choices(accents)))
            .child(section(
                Key::SettingsExtensions,
                extensions.into_any_element(),
            ))
            .into_any_element()
    }

    // History

    fn render_history(&self, entries: &[Entry], cx: &mut Context<Self>) -> AnyElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let busy = self.reversing.is_some() || self.applying.is_some();
        let zone = TimeZone::system();
        let today = Timestamp::now().to_zoned_datetime(zone.clone()).date();
        let day_format = DateFormat::parse(language.text(Key::HistoryDayFormat));
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut last_day = None;
        for (at, entry) in entries.iter().enumerate() {
            let when = entry.created.to_zoned_datetime(zone.clone());
            let day = when.date();
            if last_day != Some(day) {
                last_day = Some(day);
                let label = if day == today {
                    language.text(Key::HistoryToday).to_owned()
                } else if today.yesterday().ok() == Some(day) {
                    language.text(Key::HistoryYesterday).to_owned()
                } else {
                    let mut text = String::new();
                    day_format.format(when.datetime(), language.locale(), &mut text);
                    text
                };
                rows.push(
                    div()
                        .pt_3()
                        .pb_1()
                        .text_size(TEXT_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .child(label)
                        .into_any_element(),
                );
            }
            rows.push(self.render_history_row(at, entry, busy, language, cx));
        }
        let empty = entries.is_empty().then(|| {
            div()
                .py_4()
                .text_color(p.muted)
                .child(language.text(Key::HistoryEmpty))
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .child(self.sheet_title(Key::HistoryTitle, true, cx))
            .child(
                div()
                    .id("history-rows")
                    .max_h(px(420.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(empty),
            )
            .into_any_element()
    }

    fn render_history_row(
        &self,
        at: usize,
        entry: &Entry,
        busy: bool,
        language: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::tokens(cx).p;
        let count = entry.items as usize;
        let (what, undone) = match &entry.kind {
            EntryKind::Apply => (
                language.count(Key::HistoryApplyOne, Key::HistoryApplyOther, count),
                !entry.undoable,
            ),
            EntryKind::Undo { .. } => (
                language.count(Key::HistoryUndoOne, Key::HistoryUndoOther, count),
                false,
            ),
            EntryKind::Redo { .. } => (
                language.count(Key::HistoryRedoOne, Key::HistoryRedoOther, count),
                !entry.undoable,
            ),
        };
        let (state, tone) = match &entry.state {
            EntryState::Complete if undone => {
                (Some(language.text(Key::HistoryUndone).to_owned()), p.muted)
            }
            EntryState::Complete => (None, p.muted),
            EntryState::Stopped { step, error } => (
                Some(language.fill(
                    Key::HistoryStopped,
                    &[("step", &language.number(*step)), ("error", error)],
                )),
                p.warning,
            ),
            EntryState::Interrupted { .. } => (
                Some(language.text(Key::HistoryInterrupted).to_owned()),
                p.danger,
            ),
        };
        let time = entry
            .created
            .to_zoned_datetime(TimeZone::system())
            .strftime("%H:%M")
            .to_string();
        let action = if entry.undoable {
            let id = entry.id.clone();
            Some(
                Button::new(("history-undo", at))
                    .small()
                    .label(language.text(Key::HistoryUndo))
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.undo_entry(id.clone(), cx);
                    })),
            )
        } else if entry.redoable {
            let id = entry.id.clone();
            Some(
                Button::new(("history-redo", at))
                    .small()
                    .label(language.text(Key::HistoryRedo))
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.redo_newest(id.clone(), cx);
                    })),
            )
        } else {
            None
        };
        div()
            .h(px(40.))
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(p.hairline)
            .child(div().flex_none().w(px(44.)).text_color(p.muted).child(time))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(p.text)
                    .child(what),
            )
            .children(state.map(|state| {
                div()
                    .flex_none()
                    .max_w(px(220.))
                    .truncate()
                    .text_size(TEXT_SM)
                    .text_color(tone)
                    .child(state)
            }))
            .children(action)
            .into_any_element()
    }

    // Recovery

    fn render_recovery(&self, entries: &[Entry], cx: &mut Context<Self>) -> AnyElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let Some(entry) = entries.first() else {
            return div().into_any_element();
        };
        let mut date = String::new();
        DateFormat::parse(language.text(Key::RecoveryDateFormat)).format(
            entry
                .created
                .to_zoned_datetime(TimeZone::system())
                .datetime(),
            language.locale(),
            &mut date,
        );
        let count = entry.items as usize;
        let done = match entry.state {
            EntryState::Interrupted { done } => done,
            _ => entry.items,
        };
        let (one, other) = match entry.kind {
            EntryKind::Apply => (Key::RecoveryApplyOne, Key::RecoveryApplyOther),
            EntryKind::Undo { .. } | EntryKind::Redo { .. } => {
                (Key::RecoveryUndoOne, Key::RecoveryUndoOther)
            }
        };
        let body = language.fill(
            if count == 1 { one } else { other },
            &[
                ("count", &language.number(count as u64)),
                ("done", &language.number(done)),
                ("date", &date),
            ],
        );
        let more = (entries.len() > 1).then(|| {
            language.fill(
                Key::RecoveryMore,
                &[("count", &language.number(entries.len() as u64 - 1))],
            )
        });
        let busy = self.reversing.is_some();
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.sheet_title(Key::RecoveryTitle, false, cx))
            .child(div().text_color(p.text).child(body))
            .child(
                div()
                    .text_color(p.muted)
                    .child(language.text(Key::RecoveryChoice)),
            )
            .children(more.map(|more| div().text_size(TEXT_SM).text_color(p.muted).child(more)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("recover-later")
                            .ghost()
                            .label(language.text(Key::RecoveryLater))
                            .disabled(busy)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.close_sheet(window, cx);
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("recover-finish")
                            .label(language.text(Key::RecoveryFinish))
                            .disabled(busy)
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(RecoverFinish), cx);
                            }),
                    )
                    .child(
                        Button::new("recover-rollback")
                            .primary()
                            .label(language.text(Key::RecoveryRollback))
                            .loading(busy)
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(RecoverRollback), cx);
                            }),
                    ),
            )
            .into_any_element()
    }
}

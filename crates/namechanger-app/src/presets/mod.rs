//! The presets popover of the Rules pane: save the rules under a name, apply, rename in place,
//! duplicate, export, import and delete presets. Applying replaces the rule list as one undoable
//! edit; a delete can be taken back from the notice it leaves. The folder is read again every
//! time the popover opens, so presets the CLI saved show up.
//!
//! Keys: up and down choose a preset, Enter applies it (or saves, when the name field holds
//! text), F2 renames it, Escape closes.

pub mod store;

use std::path::PathBuf;

use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    MouseButton, PathPromptOptions, Subscription, Window, actions, div, prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::{Disableable, Icon, Sizable};
use namechanger_core::{Preset, RuleList};

use crate::i18n::{self, Key, Language};
use crate::theme::{self, ICON_SM, RADIUS, TEXT_SM};
use store::Saved;

actions!(presets, [TogglePresets, RenamePreset]);

const CONTEXT: &str = "Presets";

/// The most presets shown before the list scrolls.
const VISIBLE: usize = 9;
const ROW: gpui::Pixels = px(32.);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-p", TogglePresets, None),
        KeyBinding::new("f2", RenamePreset, Some(CONTEXT)),
    ]);
}

pub enum PresetEvent {
    /// Replace the rule list with this preset's.
    Apply(Preset),
    Close,
}

impl EventEmitter<PresetEvent> for PresetPanel {}

/// A preset being renamed in place.
struct Renaming {
    path: PathBuf,
    input: Entity<InputState>,
    _subscription: Subscription,
}

pub struct PresetPanel {
    folder: Option<PathBuf>,
    saved: Vec<Saved>,
    /// The rules a save stores, as the window last composed them.
    rules: RuleList,
    name: Entity<InputState>,
    chosen: Option<usize>,
    /// The preset applied last, marked with a check.
    applied: Option<PathBuf>,
    renaming: Option<Renaming>,
    /// The last deleted preset's path, file contents and name, until it is restored or the
    /// popover closes.
    deleted: Option<(PathBuf, String, String)>,
    /// What the last action said: a failure in words, in the danger tone.
    error: Option<String>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl PresetPanel {
    pub fn new(rules: RuleList, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = i18n::language(cx);
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language.text(Key::PresetSavePlaceholder))
        });
        let subscriptions =
            vec![
                cx.subscribe_in(
                    &name,
                    window,
                    |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => this.confirm(window, cx),
                        InputEvent::Change => cx.notify(),
                        InputEvent::Focus | InputEvent::Blur => {}
                    },
                ),
            ];
        name.update(cx, |input, cx| input.focus(window, cx));
        let mut panel = Self {
            folder: namechanger_fs::data_dir().map(|dir| store::folder(&dir)),
            saved: Vec::new(),
            rules,
            name,
            chosen: None,
            applied: None,
            renaming: None,
            deleted: None,
            error: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        panel.reload();
        panel
    }

    /// The rules a save stores.
    pub fn set_rules(&mut self, rules: RuleList) {
        self.rules = rules;
    }

    fn reload(&mut self) {
        self.saved = self.folder.as_deref().map(store::list).unwrap_or_default();
        self.chosen = self
            .chosen
            .filter(|_| !self.saved.is_empty())
            .map(|at| at.min(self.saved.len() - 1));
    }

    fn report<T>(&mut self, result: Result<T, store::StoreError>) -> Option<T> {
        match result {
            Ok(value) => {
                self.error = None;
                Some(value)
            }
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        }
    }

    fn typed_name(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    /// Enter in the name field: save under the typed name, or apply the chosen preset.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.typed_name(cx);
        if name.is_empty() {
            if let Some(at) = self.chosen {
                self.apply(at, cx);
            }
            return;
        }
        let Some(folder) = self.folder.clone() else {
            return;
        };
        if let Some(path) = self.report(store::save(&folder, &name, &self.rules)) {
            self.reload();
            self.chosen = self.saved.iter().position(|saved| saved.path == path);
            self.applied = Some(path);
            self.name
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    fn apply(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(path) = self.saved.get(at).map(|saved| saved.path.clone()) else {
            return;
        };
        self.chosen = Some(at);
        if let Some(preset) = self.report(store::read(&path)) {
            self.applied = Some(path);
            cx.emit(PresetEvent::Apply(preset));
        }
        cx.notify();
    }

    fn start_rename(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.saved.get(at) else {
            return;
        };
        self.chosen = Some(at);
        let path = saved.path.clone();
        let value = saved.name.clone();
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(value, window, cx);
            state
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.finish_rename(window, cx),
                InputEvent::Change | InputEvent::Focus => {}
            },
        );
        input.update(cx, |input, cx| input.focus(window, cx));
        self.renaming = Some(Renaming {
            path,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        let name = renaming.input.read(cx).value().trim().to_owned();
        let unchanged = self
            .saved
            .iter()
            .any(|saved| saved.path == renaming.path && saved.name == name);
        if let Some(folder) = self.folder.clone()
            && !name.is_empty()
            && !unchanged
        {
            let language = i18n::language(cx);
            if store::exists(&folder, &name, Some(&renaming.path)) {
                self.error = Some(language.fill(Key::PresetNameTaken, &[("name", &name)]));
            } else if let Some(path) = self.report(store::rename(&folder, &renaming.path, &name)) {
                if self.applied.as_ref() == Some(&renaming.path) {
                    self.applied = Some(path.clone());
                }
                self.reload();
                self.chosen = self.saved.iter().position(|saved| saved.path == path);
            }
        }
        self.name.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            self.name.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
        }
    }

    fn duplicate(&mut self, at: usize, cx: &mut Context<Self>) {
        let (Some(folder), Some(saved)) = (self.folder.clone(), self.saved.get(at)) else {
            return;
        };
        let language = i18n::language(cx);
        let base = language.fill(Key::PresetCopyName, &[("name", &saved.name)]);
        let name = store::free_name(&folder, &base);
        let path = saved.path.clone();
        if let Some(preset) = self.report(store::read(&path))
            && let Some(path) = self.report(store::save(&folder, &name, &preset.rules))
        {
            self.reload();
            self.chosen = self.saved.iter().position(|saved| saved.path == path);
        }
        cx.notify();
    }

    fn delete(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(saved) = self.saved.get(at).cloned() else {
            return;
        };
        if let Some(contents) = self.report(store::delete(&saved.path)) {
            if self.applied.as_ref() == Some(&saved.path) {
                self.applied = None;
            }
            self.deleted = Some((saved.path, contents, saved.name));
            self.reload();
        }
        cx.notify();
    }

    fn undo_delete(&mut self, cx: &mut Context<Self>) {
        if let Some((path, contents, _)) = self.deleted.take() {
            self.report(store::restore(&path, &contents));
            self.reload();
            self.chosen = self.saved.iter().position(|saved| saved.path == path);
        }
        cx.notify();
    }

    fn export(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(saved) = self.saved.get(at).cloned() else {
            return;
        };
        let Some(preset) = self.report(store::read(&saved.path)) else {
            cx.notify();
            return;
        };
        let directory = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let suggested = format!("{}.toml", saved.name);
        let prompt = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = prompt.await {
                let _ = this.update(cx, |this, cx| {
                    this.report(store::export(&path, &preset));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(i18n::t(cx, Key::PresetImportPrompt).into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await {
                let _ = this.update(cx, |this, cx| {
                    let mut last = None;
                    for path in paths {
                        if let Some(name) = this.report(store::import(&folder, &path)) {
                            last = Some(name);
                        }
                    }
                    this.reload();
                    if let Some(name) = last {
                        this.chosen = this.saved.iter().position(|saved| saved.name == name);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.saved.is_empty() {
            return;
        }
        let last = self.saved.len() - 1;
        self.chosen = Some(match self.chosen {
            None if delta > 0 => 0,
            None => last,
            Some(at) => at.saturating_add_signed(delta).min(last),
        });
        cx.notify();
    }

    /// The rows the control socket reports: `*` on the chosen one, `✓` on the applied one.
    pub fn control_rows(&self) -> Vec<String> {
        self.saved
            .iter()
            .enumerate()
            .map(|(at, saved)| {
                let chosen = if self.chosen == Some(at) { "*" } else { " " };
                let applied = if self.applied.as_ref() == Some(&saved.path) {
                    " ✓"
                } else {
                    ""
                };
                format!("{chosen}{}{applied}", saved.name)
            })
            .collect()
    }

    fn render_row(
        &self,
        at: usize,
        saved: &Saved,
        language: Language,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = theme::tokens(cx).p;
        let chosen = self.chosen == Some(at);
        if let Some(renaming) = self
            .renaming
            .as_ref()
            .filter(|renaming| renaming.path == saved.path)
        {
            return div()
                .h(ROW)
                .flex()
                .items_center()
                .child(Input::new(&renaming.input).w_full())
                .into_any_element();
        }
        let applied = self.applied.as_ref() == Some(&saved.path);
        let broken = saved.error.clone();
        let entity = cx.entity();
        let focus = self.focus.clone();
        let menu = Button::new(("preset-menu", at))
            .ghost()
            .xsmall()
            .icon(Icon::empty().path(theme::icon("more")))
            .tab_stop(false)
            .tooltip(language.text(Key::TipRowMenu))
            .dropdown_menu(move |menu, _, _| {
                let entity = entity.clone();
                let item = |key: Key| PopupMenuItem::new(language.text(key));
                menu.action_context(focus.clone())
                    .item(item(Key::PresetRename).on_click({
                        let entity = entity.clone();
                        move |_, window, cx| {
                            entity.update(cx, |this, cx| this.start_rename(at, window, cx));
                        }
                    }))
                    .item(item(Key::MenuDuplicate).on_click({
                        let entity = entity.clone();
                        move |_, _, cx| entity.update(cx, |this, cx| this.duplicate(at, cx))
                    }))
                    .item(item(Key::PresetExport).on_click({
                        let entity = entity.clone();
                        move |_, _, cx| entity.update(cx, |this, cx| this.export(at, cx))
                    }))
                    .separator()
                    .item(item(Key::MenuDelete).on_click({
                        let entity = entity.clone();
                        move |_, _, cx| entity.update(cx, |this, cx| this.delete(at, cx))
                    }))
            });
        div()
            .id(("preset", at))
            .h(ROW)
            .pl_3()
            .pr_1()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(6.))
            .when(chosen, |row| row.bg(p.chosen))
            .when(!chosen, |row| row.hover(|style| style.bg(p.chosen)))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.start_rename(at, window, cx);
                } else {
                    this.apply(at, cx);
                }
            }))
            .child(div().flex_none().w(ICON_SM).children(applied.then(|| {
                svg()
                    .path(theme::icon("check"))
                    .size(ICON_SM)
                    .text_color(p.text)
            })))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if broken.is_some() { p.danger } else { p.text })
                    .child(saved.name.clone()),
            )
            .children(broken.map(|_| {
                div()
                    .flex_none()
                    .text_size(TEXT_SM)
                    .text_color(p.danger)
                    .child(language.text(Key::PresetBroken))
            }))
            .child(div().flex_none().child(menu))
            .into_any_element()
    }
}

impl Focusable for PresetPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
}

impl Render for PresetPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::tokens(cx).p;
        let language = i18n::language(cx);
        let typed = self.typed_name(cx);
        let replaces = self
            .folder
            .as_deref()
            .is_some_and(|folder| !typed.is_empty() && store::exists(folder, &typed, None));
        let saved = std::mem::take(&mut self.saved);
        let rows: Vec<_> = saved
            .iter()
            .enumerate()
            .map(|(at, preset)| self.render_row(at, preset, language, cx))
            .collect();
        self.saved = saved;
        let empty = self.saved.is_empty().then(|| {
            div()
                .px_3()
                .py_2()
                .text_color(p.muted)
                .child(language.text(Key::PresetsEmpty))
        });
        let deleted = self.deleted.as_ref().map(|(_, _, name)| {
            div()
                .h(ROW)
                .pl_3()
                .flex()
                .items_center()
                .gap_2()
                .text_color(p.muted)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(language.fill(Key::PresetDeleted, &[("name", name)])),
                )
                .child(
                    Button::new("undo-delete")
                        .ghost()
                        .xsmall()
                        .label(language.text(Key::TipUndo))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.undo_delete(cx))),
                )
        });
        let error = self.error.clone().map(|error| {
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
                .child(error)
        });
        let list_height = ROW * self.saved.len().min(VISIBLE) as f32;
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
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
            .on_action(cx.listener(|this, _: &RenamePreset, window, cx| {
                if let Some(at) = this.chosen {
                    this.start_rename(at, window, cx);
                }
            }))
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::MoveUp, _, cx| {
                    if this.renaming.is_none() {
                        cx.stop_propagation();
                        this.step(-1, cx);
                    }
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::MoveDown, _, cx| {
                    if this.renaming.is_none() {
                        cx.stop_propagation();
                        this.step(1, cx);
                    }
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::Escape, window, cx| {
                    cx.stop_propagation();
                    if this.renaming.is_some() {
                        this.cancel_rename(window, cx);
                    } else {
                        cx.emit(PresetEvent::Close);
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.name)))
                    .child(
                        Button::new("save-preset")
                            .primary()
                            .disabled(typed.is_empty())
                            .label(language.text(if replaces {
                                Key::PresetReplace
                            } else {
                                Key::PresetSave
                            }))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.confirm(window, cx);
                            })),
                    ),
            )
            .children(error)
            .child(
                div()
                    .id("preset-list")
                    .h(list_height)
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .children(empty)
            .children(deleted)
            .child(div().h_px().mx_1().bg(p.hairline))
            .child(
                div().flex().child(
                    Button::new("import-preset")
                        .ghost()
                        .small()
                        .icon(Icon::empty().path(theme::icon("download")))
                        .label(language.text(Key::PresetImport))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import(cx))),
                ),
            )
    }
}

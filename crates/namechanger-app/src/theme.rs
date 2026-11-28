//! Design tokens from `docs/design.md`: one palette per mode, the accent presets, sizes, the
//! embedded fonts and icons, and gpui-component restyled with them.
//!
//! Views read colors through [`tokens`], which [`apply`] resolves from the mode and the accent.
//! Sizes are constants because they do not change with the theme.

use std::borrow::Cow;

use gpui::{App, AssetSource, Global, Pixels, Rgba, SharedString, px};
use gpui_component::{Theme, ThemeMode, theme::ThemeRegistry};
use serde::{Deserialize, Serialize};

use crate::i18n::Key;

const fn hex(rgb: u32) -> Rgba {
    hexa(rgb, 1.0)
}

const fn hexa(rgb: u32, a: f32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a,
    }
}

/// The neutral colors of one mode. Layered by lightness: closer to the viewer is lighter.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// The window behind the panes.
    pub frame: Rgba,
    /// Panes: the rule list, the file list, the inspector.
    pub surface: Rgba,
    /// Cards, fields and rule rows inside a pane.
    pub raised: Rgba,
    /// Popovers and sheets.
    pub overlay: Rgba,
    /// The selected file row: a gray tint, the text stays strongest.
    pub selected: Rgba,
    /// Hover on rows and quiet buttons.
    pub hover: Rgba,
    /// The chosen row in a popover: a gray tint one step lighter than `overlay` in dark mode.
    pub chosen: Rgba,
    pub hairline: Rgba,
    /// The stronger rule under a table header.
    pub rule: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// Unchanged rows and empty values. Still AA on every surface.
    pub faint: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
}

pub const DARK: Palette = Palette {
    frame: hex(0x0c0d10),
    surface: hex(0x131519),
    raised: hex(0x1b1e23),
    overlay: hex(0x252a31),
    selected: hex(0x23272e),
    hover: hex(0x1a1d22),
    chosen: hex(0x292e36),
    hairline: hex(0x22252b),
    rule: hex(0x30343b),
    text: hex(0xeceef2),
    muted: hex(0xa3a9b4),
    faint: hex(0x8f95a0),
    warning: hex(0xf0b43c),
    danger: hex(0xff6b66),
};

pub const LIGHT: Palette = Palette {
    frame: hex(0xe6e8ec),
    surface: hex(0xf5f6f8),
    raised: hex(0xffffff),
    overlay: hex(0xffffff),
    selected: hex(0xe3e6eb),
    hover: hex(0xeceef1),
    chosen: hex(0xe3e6eb),
    hairline: hex(0xe2e4e8),
    rule: hex(0xcfd2d8),
    text: hex(0x15171b),
    muted: hex(0x4d535c),
    faint: hex(0x5d636d),
    warning: hex(0x8a5a00),
    danger: hex(0xc0262a),
};

/// The accent presets the user picks from in settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentId {
    #[default]
    Lagoon,
    Iris,
    Flamingo,
    Lime,
    Tangerine,
    Cobalt,
}

#[derive(Clone, Copy, Debug)]
pub struct Accent {
    pub id: AccentId,
    pub name: Key,
    /// The fill of primary buttons, focus rings and tints, per mode.
    pub dark: Rgba,
    pub light: Rgba,
    /// Text on the fill, picked by contrast: white for deep fills, near-black for bright ones.
    pub label: Rgba,
}

pub const ACCENTS: [Accent; 6] = [
    Accent {
        id: AccentId::Lagoon,
        name: Key::AccentLagoon,
        dark: hex(0x22c8e0),
        light: hex(0x12b5cc),
        label: hex(0x061316),
    },
    Accent {
        id: AccentId::Iris,
        name: Key::AccentIris,
        dark: hex(0x7050f2),
        light: hex(0x7050f2),
        label: hex(0xffffff),
    },
    Accent {
        id: AccentId::Flamingo,
        name: Key::AccentFlamingo,
        dark: hex(0xff5fa8),
        light: hex(0xff5fa8),
        label: hex(0x1a0710),
    },
    Accent {
        id: AccentId::Lime,
        name: Key::AccentLime,
        dark: hex(0xb8f04a),
        light: hex(0x9fdc2a),
        label: hex(0x0f1503),
    },
    Accent {
        id: AccentId::Tangerine,
        name: Key::AccentTangerine,
        dark: hex(0xc44005),
        light: hex(0xc44005),
        label: hex(0xffffff),
    },
    Accent {
        id: AccentId::Cobalt,
        name: Key::AccentCobalt,
        dark: hex(0x3a62f5),
        light: hex(0x3a62f5),
        label: hex(0xffffff),
    },
];

/// How strongly the accent tints the changed span of a new name and the drop target.
pub const TINT: f32 = 0.24;

impl Accent {
    pub fn get(id: AccentId) -> &'static Accent {
        ACCENTS
            .iter()
            .find(|accent| accent.id == id)
            .unwrap_or(&ACCENTS[0])
    }
}

/// The colors every view reads, resolved for the current mode and accent.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    pub accent_id: AccentId,
    pub p: Palette,
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// The changed span of a new name.
    pub accent_tint: Rgba,
}

impl Global for Tokens {}

impl Tokens {
    pub fn resolve(dark: bool, accent_id: AccentId) -> Self {
        let accent = Accent::get(accent_id);
        let (p, fill) = if dark {
            (DARK, accent.dark)
        } else {
            (LIGHT, accent.light)
        };
        Self {
            dark,
            accent_id,
            p,
            accent: fill,
            on_accent: accent.label,
            accent_tint: Rgba { a: TINT, ..fill },
        }
    }
}

/// The current tokens. [`init`] installs them before any window opens.
pub fn tokens(cx: &App) -> Tokens {
    *cx.global::<Tokens>()
}

/// Geist for everything, Geist Mono only for patterns. Embedded, see `assets/fonts`.
pub const SANS: &str = "Geist";
pub const MONO: &str = "Geist Mono";

pub const RADIUS: Pixels = px(8.);
pub const TEXT_BASE: Pixels = px(15.);
pub const TEXT_SM: Pixels = px(13.);
pub const ICON_SM: Pixels = px(14.);

/// Height of a file list row.
pub const FILE_ROW: Pixels = px(32.);
/// Height of a pane header and of the file list's column header.
pub const HEADER: Pixels = px(44.);
/// Height of the Apply bar.
pub const APPLY_BAR: Pixels = px(56.);
/// Width of the rule list column.
pub const RULES_WIDTH: Pixels = px(300.);
/// Width of the inspector panel.
pub const INSPECTOR_WIDTH: Pixels = px(300.);
/// Width of the status column. Longer reasons truncate and show in full in a tooltip.
pub const STATUS_WIDTH: Pixels = px(200.);
/// Height of a rule row, including the gap below it.
pub const RULE_ROW: Pixels = px(40.);
/// How far a nested rule row is indented.
pub const RULE_INDENT: Pixels = px(24.);

/// Embedded icons, `icons/<name>.svg` from the Hugeicons free set (MIT, see `assets/icons`).
pub struct Assets;

macro_rules! embedded {
    ($($name:literal),+ $(,)?) => {
        fn embedded(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("icons/", $name, ".svg") => {
                    Some(include_bytes!(concat!("../assets/icons/", $name, ".svg")))
                })+
                _ => None,
            }
        }
    };
}

embedded!(
    "alert",
    "arrow-down",
    "arrow-up",
    "check",
    "chevron-down",
    "close",
    "download",
    "filter",
    "folder",
    "help",
    "history",
    "more",
    "plus",
    "redo",
    "search",
    "settings",
    "sidebar",
    "sort",
    "undo",
);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(embedded(path).map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// An icon's asset path.
pub fn icon(name: &str) -> SharedString {
    format!("icons/{name}.svg").into()
}

/// Loads the embedded fonts and initializes gpui-component with the tokens. Call once per app
/// run, before any window opens.
pub fn init(dark: bool, accent: AccentId, cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Regular.ttf")),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("cannot load the embedded fonts: {error}");
    }
    // gpui-component resolves its default families by listing every installed font, which
    // costs over 100 ms of startup on macOS. A theme that names its families before
    // `gpui_component::init` skips the listing; the registry's themes are put back after it.
    let mut theme = Theme::default();
    theme.font_family = SANS.into();
    theme.mono_font_family = MONO.into();
    cx.set_global(theme);
    gpui_component::init(cx);
    let registry = ThemeRegistry::global(cx);
    let light = registry.default_light_theme().clone();
    let dark_theme = registry.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark_theme;
    apply(dark, accent, cx);
}

/// Switches the mode or the accent: resolves the tokens and restyles gpui-component.
pub fn apply(dark: bool, accent: AccentId, cx: &mut App) {
    let tokens = Tokens::resolve(dark, accent);
    cx.set_global(tokens);
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    // A second `update` after the mode change, so the mode load does not replace the colors.
    Theme::update(cx, |theme| {
        theme.font_family = SANS.into();
        theme.mono_font_family = MONO.into();
        theme.font_size = TEXT_BASE;
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS;
        theme.shadow = false;
        let p = tokens.p;
        let colors = &mut theme.colors;
        colors.background = p.frame.into();
        colors.foreground = p.text.into();
        colors.border = p.hairline.into();
        colors.input = p.rule.into();
        colors.muted = p.raised.into();
        colors.muted_foreground = p.muted.into();
        colors.popover = p.overlay.into();
        colors.popover_foreground = p.text.into();
        colors.primary = tokens.accent.into();
        colors.primary_hover = tokens.accent.into();
        colors.primary_active = tokens.accent.into();
        colors.primary_foreground = tokens.on_accent.into();
        colors.button_primary = tokens.accent.into();
        colors.button_primary_hover = tokens.accent.into();
        colors.button_primary_active = tokens.accent.into();
        colors.button_primary_foreground = tokens.on_accent.into();
        colors.secondary = p.raised.into();
        colors.secondary_hover = p.selected.into();
        colors.secondary_active = p.selected.into();
        colors.secondary_foreground = p.text.into();
        // Menu highlights and ghost button hovers: `chosen` shows on the overlay in dark mode.
        colors.accent = p.chosen.into();
        colors.accent_foreground = p.text.into();
        colors.ring = tokens.accent.into();
        colors.caret = tokens.accent.into();
        colors.selection = tokens.accent_tint.into();
        colors.title_bar = p.frame.into();
        colors.title_bar_border = p.frame.into();
        colors.overlay = Rgba {
            a: 0.5,
            ..hex(0x000000)
        }
        .into();
        colors.list_hover = p.hover.into();
        colors.list_active = p.selected.into();
        colors.scrollbar = Rgba { a: 0., ..p.surface }.into();
        colors.scrollbar_thumb = p.rule.into();
        colors.scrollbar_thumb_hover = p.faint.into();
    });
}

/// Relative luminance and contrast ratio after WCAG 2.
#[cfg(test)]
fn contrast(a: Rgba, b: Rgba) -> f32 {
    fn channel(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `top` with its alpha painted over the opaque `bottom`.
#[cfg(test)]
fn over(top: Rgba, bottom: Rgba) -> Rgba {
    let mix = |t: f32, b: f32| t * top.a + b * (1. - top.a);
    Rgba {
        r: mix(top.r, bottom.r),
        g: mix(top.g, bottom.g),
        b: mix(top.b, bottom.b),
        a: 1.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AA: f32 = 4.5;

    /// Every text and surface pair the views draw, in both modes and with every accent.
    #[test]
    fn every_text_and_surface_pair_meets_wcag_aa() {
        let mut failures = Vec::new();
        for dark in [true, false] {
            for accent in ACCENTS {
                let t = Tokens::resolve(dark, accent.id);
                let p = t.p;
                let surfaces = [
                    ("frame", p.frame),
                    ("surface", p.surface),
                    ("raised", p.raised),
                    ("overlay", p.overlay),
                    ("selected", p.selected),
                    ("hover", p.hover),
                    ("chosen", p.chosen),
                ];
                let mut pairs = vec![("label on accent".to_owned(), t.on_accent, t.accent)];
                for (surface, color) in surfaces {
                    for (ink, text) in [
                        ("text", p.text),
                        ("muted", p.muted),
                        ("faint", p.faint),
                        ("warning", p.warning),
                        ("danger", p.danger),
                    ] {
                        pairs.push((format!("{ink} on {surface}"), text, color));
                    }
                    pairs.push((
                        format!("text on the changed span over {surface}"),
                        p.text,
                        over(t.accent_tint, color),
                    ));
                }
                for (what, text, background) in pairs {
                    let ratio = contrast(text, background);
                    if ratio < AA {
                        failures.push(format!(
                            "{} {:?}: {what} {ratio:.2}",
                            if dark { "dark" } else { "light" },
                            accent.id
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "below AA:\n{}", failures.join("\n"));
    }

    #[test]
    fn contrast_matches_known_values() {
        assert!((contrast(hex(0x000000), hex(0xffffff)) - 21.).abs() < 0.01);
        assert!((contrast(hex(0x777777), hex(0xffffff)) - 4.48).abs() < 0.01);
    }

    #[test]
    fn layers_get_lighter_toward_the_viewer() {
        let luminance = |c: Rgba| c.r + c.g + c.b;
        for p in [DARK, LIGHT] {
            assert!(luminance(p.frame) < luminance(p.surface));
            assert!(luminance(p.surface) < luminance(p.raised));
        }
        assert!(luminance(DARK.raised) < luminance(DARK.overlay));
    }
}

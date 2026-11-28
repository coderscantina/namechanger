//! Role tokens from `docs/design.md` and gpui-component restyled with them. Dark only, and the
//! values are placeholders until milestone 08 picks the accent and the light theme.

use std::borrow::Cow;

use gpui::{App, Pixels, Rgba, px};
use gpui_component::{Theme, ThemeMode, theme::ThemeRegistry};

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

/// The window behind every pane.
pub const FRAME: Rgba = hex(0x0b0c0e);
/// Panes: the rule list and the file list.
pub const SURFACE: Rgba = hex(0x131518);
/// Cards and rows inside a pane.
pub const RAISED: Rgba = hex(0x1b1e23);
/// Popovers and the row being dragged.
pub const OVERLAY: Rgba = hex(0x262a31);
pub const TEXT: Rgba = hex(0xe8ebf0);
pub const MUTED: Rgba = hex(0x8b93a0);
pub const FAINT: Rgba = hex(0x4d535d);
pub const ACCENT: Rgba = hex(0x7aa2ff);
pub const ACCENT_TEXT: Rgba = hex(0xb3c9ff);
/// The changed span of a new name.
pub const ACCENT_TINT: Rgba = hexa(0x7aa2ff, 0.22);
/// The selected file row.
pub const SELECTION: Rgba = hexa(0x7aa2ff, 0.14);
pub const HAIRLINE: Rgba = hex(0x22262c);

/// Geist for everything, Geist Mono only for patterns. Embedded, see `assets/fonts`.
pub const SANS: &str = "Geist";
pub const MONO: &str = "Geist Mono";

pub const RADIUS: Pixels = px(8.);
pub const TEXT_BASE: Pixels = px(15.);
pub const TEXT_SM: Pixels = px(13.);

/// Height of a file list row.
pub const FILE_ROW: Pixels = px(28.);
/// Height of a rule row, including the gap below it.
pub const RULE_ROW: Pixels = px(40.);
/// How far a nested rule row is indented.
pub const RULE_INDENT: Pixels = px(24.);

/// Loads the embedded fonts, initializes gpui-component and restyles it with the tokens. Call
/// once per app run, before any window opens.
pub fn init(cx: &mut App) {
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
    let dark = registry.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;

    Theme::change(ThemeMode::Dark, None, cx);
    // A second `update` after the mode change, so the mode load does not replace the colors.
    Theme::update(cx, |theme| {
        theme.font_size = TEXT_BASE;
        theme.radius = RADIUS;
        theme.shadow = false;
        let colors = &mut theme.colors;
        colors.background = FRAME.into();
        colors.foreground = TEXT.into();
        colors.border = HAIRLINE.into();
        colors.input = HAIRLINE.into();
        colors.muted = RAISED.into();
        colors.muted_foreground = MUTED.into();
        colors.popover = OVERLAY.into();
        colors.popover_foreground = TEXT.into();
        colors.primary = ACCENT.into();
        colors.primary_foreground = FRAME.into();
        colors.ring = ACCENT.into();
        colors.caret = ACCENT.into();
        colors.selection = ACCENT_TINT.into();
        colors.title_bar = FRAME.into();
        colors.title_bar_border = FRAME.into();
    });
}

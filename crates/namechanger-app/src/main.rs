//! The NameChanger window.
//!
//! - `namechanger-app [PATH...]` opens a window and imports the paths, as a drop would.
//! - `NAMECHANGER_CONTROL=1` opens the control socket, see [`control`].
//! - `NAMECHANGER_TIMING=1` prints when the first frame is painted and, for every keystroke in
//!   a rule edit, how long the compose took, when the frame showing it was painted and how long
//!   that frame took from render to paint, as `timing:` lines on stderr.

mod batch;
mod control;
mod editor;
mod fields;
mod file_list;
mod filters;
mod i18n;
mod inspector;
mod os_open;
mod presets;
mod preview;
mod rule_rows;
mod settings;
mod system;
mod theme;
mod workspace;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    App, AppContext, Bounds, KeyBinding, Menu, MenuItem, WindowAppearance, WindowBounds,
    WindowOptions, actions, px, size,
};
use namechanger_core::product;

use crate::settings::{Settings, ThemeChoice};
use crate::workspace::Workspace;

actions!(app, [Quit]);

static STARTED: OnceLock<Instant> = OnceLock::new();

/// Whether `NAMECHANGER_TIMING=1` asks for `timing:` lines.
pub(crate) fn timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("NAMECHANGER_TIMING").is_some_and(|v| v == "1"))
}

/// Prints, once per run and with `NAMECHANGER_TIMING=1`, how long the first frame took from
/// `main` and the wall clock at that moment, so a launcher can add the time before `main`.
pub(crate) fn first_frame(window: &str) {
    static PRINTED: AtomicBool = AtomicBool::new(false);
    if !timing_enabled() || PRINTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let since_main = STARTED
        .get()
        .map_or(0., |started| started.elapsed().as_secs_f64() * 1e3);
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0., |since| since.as_secs_f64() * 1e3);
    eprintln!("timing: first-frame window={window} main_ms={since_main:.2} unix_ms={unix_ms:.3}");
}

fn main() -> ExitCode {
    STARTED.get_or_init(Instant::now);
    let mut paths = Vec::new();
    for arg in std::env::args_os().skip(1) {
        if arg == "--help" || arg == "-h" {
            println!("usage: namechanger-app [PATH...]");
            return ExitCode::SUCCESS;
        }
        paths.push(PathBuf::from(arg));
    }
    let app = gpui_platform::application().with_assets(theme::Assets);
    let opened = os_open::register(&app);
    app.run(move |cx: &mut App| {
        let settings = Settings::load();
        cx.set_global(settings.language.resolve());
        cx.set_reduce_motion(system::reduce_motion());
        let dark = match settings.theme {
            ThemeChoice::System => matches!(
                cx.window_appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
        };
        theme::init(dark, settings.accent, cx);
        file_list::bind_keys(cx);
        editor::bind_keys(cx);
        workspace::bind_keys(cx);
        presets::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus([Menu {
            name: product::NAME.into(),
            items: vec![
                MenuItem::action("Settings…", workspace::OpenSettings),
                MenuItem::action("History…", workspace::OpenHistory),
                MenuItem::separator(),
                MenuItem::action("Quit", Quit),
            ],
            disabled: false,
        }]);
        if control::enabled() {
            control::listen(cx);
        }
        if let Err(error) = open_window(settings, paths, cx) {
            eprintln!("cannot open the window: {error}");
            cx.quit();
        }
        os_open::listen(opened, cx);
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

fn open_window(settings: Settings, paths: Vec<PathBuf>, cx: &mut App) -> gpui::Result<()> {
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.), px(600.))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(product::NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Workspace::new(settings, paths, window, cx));
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })?;
    Ok(())
}

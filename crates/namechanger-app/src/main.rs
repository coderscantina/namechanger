//! The NameChanger window.
//!
//! - `namechanger-app` opens an empty window.
//! - `namechanger-app --spike [--rows N]` opens the milestone 02 spike, see [`spike`].
//! - `NAMECHANGER_CONTROL=1` opens the control socket, see [`control`].
//! - `NAMECHANGER_TIMING=1` prints when the first frame is painted, as `timing:` on stderr.

mod control;
mod file_list;
mod preview;
mod rule_rows;
mod spike;
mod theme;

use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    App, AppContext, Bounds, Context, Window, WindowBounds, WindowOptions, canvas, div, prelude::*,
    px, size,
};
use namechanger_core::product;

const DEFAULT_SPIKE_ROWS: usize = 100_000;

static STARTED: OnceLock<Instant> = OnceLock::new();

pub(crate) struct Empty;

impl Render for Empty {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(theme::FRAME).child(
            canvas(|_, _, _| {}, |_, _, _, _| first_frame("empty"))
                .absolute()
                .size_0(),
        )
    }
}

/// Prints, once per run and with `NAMECHANGER_TIMING=1`, how long the first frame took from
/// `main` and the wall clock at that moment, so a launcher can add the time before `main`.
pub(crate) fn first_frame(window: &str) {
    static PRINTED: AtomicBool = AtomicBool::new(false);
    if std::env::var_os("NAMECHANGER_TIMING").is_none_or(|value| value != "1")
        || PRINTED.swap(true, Ordering::Relaxed)
    {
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

enum Mode {
    Empty,
    Spike { rows: usize },
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Mode, String> {
    let mut spike = false;
    let mut rows = DEFAULT_SPIKE_ROWS;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--spike" => spike = true,
            "--rows" => {
                rows = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .ok_or("--rows needs a number")?;
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(if spike {
        Mode::Spike { rows }
    } else {
        Mode::Empty
    })
}

fn main() -> ExitCode {
    STARTED.get_or_init(Instant::now);
    let mode = match parse_args(std::env::args().skip(1)) {
        Ok(mode) => mode,
        Err(message) => {
            eprintln!("{message}\nusage: namechanger-app [--spike [--rows N]]");
            return ExitCode::FAILURE;
        }
    };
    gpui_platform::application().run(move |cx: &mut App| {
        theme::init(cx);
        file_list::bind_keys(cx);
        if control::enabled() {
            control::listen(cx);
        }
        let opened = match mode {
            Mode::Empty => open_empty(cx),
            Mode::Spike { rows } => spike::open(rows, cx),
        };
        if let Err(error) = opened {
            eprintln!("cannot open the window: {error}");
            cx.quit();
        }
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

fn open_empty(cx: &mut App) -> gpui::Result<()> {
    let bounds = Bounds::centered(None, size(px(960.), px(640.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(product::NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let view = cx.new(|_| Empty);
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })?;
    Ok(())
}

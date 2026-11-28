//! Milestone 02 spike wiring: synthetic names, a trivial prefix rule and benchmarks for the
//! real [`FileList`], [`RuleRows`] and [`Latest`] modules. Throwaway, milestone 08 replaces it
//! with the rule editor on `namechanger-core`.
//!
//! `namechanger-app --spike [--rows N]` opens the window. Every keystroke in the input prefixes
//! all new names on the background executor. Timings go to stderr as `timing:` lines.
//! `spike::BenchScroll` and `spike::BenchDrag` (dispatch them through the control socket) run a
//! scripted scroll or drag and print frame times.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, KeyBinding, SharedString, Subscription, Window,
    WindowBounds, WindowOptions, actions, canvas, div, point, prelude::*, px, size,
};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::file_list::{FileList, Preview};
use crate::preview::Latest;
use crate::rule_rows::{RuleRow, RuleRows};
use crate::theme::{FRAME, HAIRLINE, MUTED, SURFACE, TEXT_SM};

actions!(spike, [BenchScroll, BenchDrag, FocusInput, FocusFiles]);

/// Stale work checks for a newer request this often.
const CHECK_EVERY: usize = 4096;
const SCROLL_SPEED: f32 = 6000.;
const BENCH_LENGTH: Duration = Duration::from_secs(4);

pub fn open(rows: usize, cx: &mut App) -> gpui::Result<()> {
    cx.bind_keys([
        KeyBinding::new("cmd-1", FocusInput, None),
        KeyBinding::new("cmd-2", FocusFiles, None),
    ]);
    let made = Instant::now();
    let names = names(rows);
    eprintln!(
        "timing: names rows={rows} ms={:.2}",
        made.elapsed().as_secs_f64() * 1e3
    );
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.), px(600.))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(namechanger_core::product::NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Spike::new(names, window, cx));
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })?;
    Ok(())
}

/// Deterministic names in the shapes the fixtures use: camera files, music, scans, downloads.
fn names(rows: usize) -> Arc<[SharedString]> {
    (0..rows)
        .map(|index| {
            let name = match index % 5 {
                0 => format!("IMG_{:05}.JPG", index % 100_000),
                1 => format!("{:02} - Song number {index}.flac", index % 99 + 1),
                2 => format!("Scan 2024-09-{:02} page {index}.pdf", index % 28 + 1),
                3 => format!(
                    "Show.S{:02}E{:02}.1080p.WEB.mkv",
                    index % 9 + 1,
                    index % 24 + 1
                ),
                _ => format!("download ({index}) final_v2.zip"),
            };
            SharedString::from(name)
        })
        .collect()
}

/// The trivial rule: `prefix` before every name. `None` when a newer keystroke made it stale.
fn prefix_all(
    names: &[SharedString],
    prefix: &str,
    stale: impl Fn() -> bool,
) -> Option<Arc<[Preview]>> {
    let mut previews = Vec::with_capacity(names.len());
    for chunk in names.chunks(CHECK_EVERY) {
        if stale() {
            return None;
        }
        previews.extend(chunk.iter().map(|name| {
            if prefix.is_empty() {
                Preview::same(name.clone())
            } else {
                Preview {
                    name: format!("{prefix}{name}").into(),
                    changed: 0..prefix.len(),
                }
            }
        }));
    }
    Some(previews.into())
}

pub struct Spike {
    files: Entity<FileList>,
    rules: Entity<RuleRows>,
    input: Entity<InputState>,
    latest: Latest,
    /// The last applied recompute: generation, work time, keystroke to shown.
    last: Option<(u64, Duration, Duration)>,
    bench: Option<Bench>,
    /// When the current frame's render started and when its paint ended.
    frame: Rc<Cell<(Instant, Instant)>>,
    first_frame: bool,
    _input_events: Subscription,
}

impl Spike {
    fn new(names: Arc<[SharedString]>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let files = cx.new(|cx| FileList::new(names, cx));
        let rules = cx.new(|_| RuleRows::new(sample_rules()));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Prefix every name"));
        let input_events =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    let text = input.read(cx).value();
                    this.recompute(text, cx);
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut spike = Self {
            files,
            rules,
            input,
            latest: Latest::default(),
            last: None,
            bench: None,
            frame: Rc::new(Cell::new((Instant::now(), Instant::now()))),
            first_frame: true,
            _input_events: input_events,
        };
        spike.recompute(SharedString::default(), cx);
        spike
    }

    fn recompute(&mut self, prefix: SharedString, cx: &mut Context<Self>) {
        let names = self.files.read(cx).old_names().clone();
        let typed = Instant::now();
        self.latest.spawn(
            cx,
            move |ticket| {
                let started = Instant::now();
                let previews = prefix_all(&names, &prefix, || ticket.is_stale())?;
                Some((ticket.generation(), previews, started.elapsed()))
            },
            move |this, (generation, previews, work), cx| {
                let shown = typed.elapsed();
                eprintln!(
                    "timing: recompute rows={} generation={generation} work_ms={:.2} shown_ms={:.2}",
                    previews.len(),
                    work.as_secs_f64() * 1e3,
                    shown.as_secs_f64() * 1e3,
                );
                this.files
                    .update(cx, |files, cx| files.set_previews(previews, cx));
                this.last = Some((generation, work, shown));
                cx.notify();
            },
        );
    }

    fn start_bench(&mut self, kind: BenchKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.bench.is_some() {
            return;
        }
        // An inactive window is throttled, which would measure the throttle.
        window.activate_window();
        if let BenchKind::Drag = kind {
            let from = self.rules.read(cx).row_point(1);
            self.rules
                .update(cx, |rules, cx| rules.begin_drag(1, from, cx));
        }
        self.bench = Some(Bench {
            kind,
            started: Instant::now(),
            previous: None,
            intervals: Vec::new(),
            builds: Vec::new(),
        });
        Self::next_bench_frame(cx.entity(), window);
    }

    fn next_bench_frame(spike: Entity<Self>, window: &Window) {
        window.on_next_frame(move |window, cx| {
            let running = spike.update(cx, |this, cx| this.bench_frame(cx));
            if running {
                Self::next_bench_frame(spike, window);
            }
        });
    }

    /// One scripted step at the start of a frame. Returns whether the bench goes on.
    fn bench_frame(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(bench) = self.bench.as_mut() else {
            return false;
        };
        let now = Instant::now();
        if let Some(previous) = bench.previous {
            bench.intervals.push(ms(now - previous));
            let (render, paint) = self.frame.get();
            bench
                .builds
                .push(ms(paint.saturating_duration_since(render)));
        }
        bench.previous = Some(now);
        let elapsed = now - bench.started;
        let t = elapsed.as_secs_f32();
        let done = elapsed >= BENCH_LENGTH;
        match bench.kind {
            BenchKind::Scroll => {
                let handle = self
                    .files
                    .read(cx)
                    .scroll_handle()
                    .0
                    .borrow()
                    .base_handle
                    .clone();
                handle.set_offset(point(px(0.), px(-SCROLL_SPEED * t)));
                self.files.update(cx, |_, cx| cx.notify());
            }
            BenchKind::Drag => self.rules.update(cx, |rules, cx| {
                if done {
                    rules.drop_drag(cx);
                    return;
                }
                // Down the list and back, nesting in the second second, lifting in the third.
                let start = rules.row_point(1);
                let phase = (t / BENCH_LENGTH.as_secs_f32()) * std::f32::consts::TAU;
                let dy = crate::theme::RULE_ROW * ((1. - phase.cos()) / 2. * 16.);
                let dx = match t as u32 {
                    1 => px(40.),
                    2 => px(-40.),
                    _ => px(0.),
                };
                rules.drag_to(start + point(dx, dy), cx);
            }),
        }
        cx.notify();
        if done && let Some(bench) = self.bench.take() {
            bench.report();
        }
        !done
    }
}

fn ms(duration: Duration) -> f32 {
    duration.as_secs_f32() * 1e3
}

#[derive(Clone, Copy, Debug)]
enum BenchKind {
    Scroll,
    Drag,
}

struct Bench {
    kind: BenchKind,
    started: Instant,
    previous: Option<Instant>,
    /// Milliseconds between frame starts.
    intervals: Vec<f32>,
    /// Milliseconds from the root render to the end of the last paint, per frame.
    builds: Vec<f32>,
}

impl Bench {
    fn report(mut self) {
        let over = self.intervals.iter().filter(|ms| **ms > 17.7).count();
        let interval = percentiles(&mut self.intervals);
        let build = percentiles(&mut self.builds);
        eprintln!(
            "timing: bench={:?} frames={} interval_ms p50={:.2} p95={:.2} p99={:.2} max={:.2} over_16.7ms={over} build_ms p50={:.2} p95={:.2} p99={:.2} max={:.2}",
            self.kind,
            self.intervals.len(),
            interval[0],
            interval[1],
            interval[2],
            interval[3],
            build[0],
            build[1],
            build[2],
            build[3],
        );
    }
}

/// p50, p95, p99 and max.
fn percentiles(samples: &mut [f32]) -> [f32; 4] {
    if samples.is_empty() {
        return [0.; 4];
    }
    samples.sort_by(f32::total_cmp);
    let at = |q: f32| samples[((samples.len() - 1) as f32 * q).round() as usize];
    [at(0.5), at(0.95), at(0.99), samples[samples.len() - 1]]
}

fn sample_rules() -> Vec<RuleRow> {
    let labels = [
        ("Date taken", 0),
        ("Reformat Date", 1),
        ("Text \" - \"", 0),
        ("Original Name", 0),
        ("Find & Replace", 1),
        ("Remove Characters", 1),
        ("Text Transform", 1),
        ("Text \"_\"", 0),
        ("Serializer", 0),
        ("Camera model", 0),
        ("Truncate", 1),
        ("Lens model", 0),
        ("ISO", 0),
        ("Smart Extract", 0),
        ("Regular Expression", 1),
        ("Hash", 0),
        ("Path Component", 0),
        ("Insert", 1),
        ("Move", 1),
        ("Extension", 0),
    ];
    labels
        .into_iter()
        .zip(0u64..)
        .map(|((label, depth), id)| RuleRow {
            id,
            label: label.into(),
            depth,
        })
        .collect()
}

impl Render for Spike {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, painted) = self.frame.get();
        self.frame.set((Instant::now(), painted));
        let frame = self.frame.clone();
        let first = std::mem::take(&mut self.first_frame);
        let count = self.files.read(cx).old_names().len();
        let status = match self.last {
            Some((generation, work, shown)) => format!(
                "{count} files · generation {generation} · work {:.1} ms · shown after {:.1} ms",
                ms(work),
                ms(shown)
            ),
            None => format!("{count} files"),
        };
        // Paints last, so it marks the end of the frame's paint.
        let probe = canvas(
            |_, _, _| {},
            move |_, _, _, _| {
                let (render, _) = frame.get();
                frame.set((render, Instant::now()));
                if first {
                    crate::first_frame("spike");
                }
            },
        )
        .absolute()
        .size_0();

        div()
            .size_full()
            .flex()
            .bg(FRAME)
            .on_action(cx.listener(|this, _: &BenchScroll, window, cx| {
                this.start_bench(BenchKind::Scroll, window, cx);
            }))
            .on_action(cx.listener(|this, _: &BenchDrag, window, cx| {
                this.start_bench(BenchKind::Drag, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusInput, window, cx| {
                this.input.update(cx, |input, cx| input.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &FocusFiles, window, cx| {
                let focus = this.files.read(cx).focus_handle().clone();
                window.focus(&focus, cx);
            }))
            .child(
                div()
                    .w(px(360.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_3()
                    .border_r_1()
                    .border_color(HAIRLINE)
                    .child(Input::new(&self.input))
                    .child(
                        div()
                            .id("rules")
                            .flex_1()
                            .overflow_y_scroll()
                            .child(self.rules.clone()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .px_3()
                            .py_2()
                            .text_size(TEXT_SM)
                            .text_color(MUTED)
                            .bg(SURFACE)
                            .border_b_1()
                            .border_color(HAIRLINE)
                            .child(div().flex_1().child("Original name"))
                            .child(div().flex_1().child("New name")),
                    )
                    .child(div().flex_1().min_h_0().child(self.files.clone()))
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .text_size(TEXT_SM)
                            .text_color(MUTED)
                            .border_t_1()
                            .border_color(HAIRLINE)
                            .child(status),
                    ),
            )
            .child(probe)
    }
}

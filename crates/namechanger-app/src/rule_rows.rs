//! The rule rows: drag a row to move it, drag right to nest it under the row above, drag left
//! to lift it out. A row with nested rows carries them along. While a row is dragged, the
//! others slide to their new places and a ghost shows where the row lands and how deep.
//!
//! Rows are a flat list with a depth of 0 or 1, the way the rule model nests changes under a
//! part. Positions are animated by hand: every row has a [`Motion`] toward its slot, and the
//! view asks for frames while any of them moves.
//!
//! The list is one tab stop: up and down select a row, alt-up and alt-down move it. Every move
//! ends in [`Reordered`] with the new order.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, DispatchPhase, EventEmitter, FocusHandle, Focusable, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Window, actions,
    canvas, div, point, prelude::*, px,
};

use crate::theme::{self, RADIUS, RULE_INDENT, RULE_ROW, TEXT_BASE};

actions!(rule_rows, [SelectPrevious, SelectNext, MoveUp, MoveDown]);

const CONTEXT: &str = "RuleRows";

/// Binds the list's keys. Call once per app run.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("alt-up", MoveUp, Some(CONTEXT)),
        KeyBinding::new("alt-down", MoveDown, Some(CONTEXT)),
    ]);
}

/// The rows after a drag or a keyboard move, top to bottom.
pub struct Reordered(pub Vec<RuleRow>);

/// How long a row takes to slide to its new place.
const SLIDE: Duration = Duration::from_millis(120);
/// How far the pointer moves before a press becomes a drag.
const DRAG_THRESHOLD: Pixels = px(4.);
/// How far right or left the pointer moves to nest or lift a row.
const NEST_THRESHOLD: Pixels = RULE_INDENT;
/// The gap between two rows, inside [`RULE_ROW`].
const GAP: Pixels = px(4.);
/// The motion key of the landing ghost; row ids are smaller.
const GHOST: u64 = u64::MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleRow {
    pub id: u64,
    pub label: SharedString,
    /// 0 for a top-level row, 1 for a row nested under the nearest top-level row above it.
    pub depth: u8,
}

pub struct RuleRows {
    rows: Vec<RuleRow>,
    motion: HashMap<u64, Motion>,
    press: Option<Press>,
    drag: Option<Drag>,
    /// The list's top-left corner in the window, from the last paint.
    origin: Rc<Cell<Point<Pixels>>>,
    selected: usize,
    focus: FocusHandle,
}

impl EventEmitter<Reordered> for RuleRows {}

impl Focusable for RuleRows {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// A slide from one point to another, eased.
#[derive(Clone, Copy)]
struct Motion {
    from: Point<Pixels>,
    to: Point<Pixels>,
    started: Instant,
    duration: Duration,
}

impl Motion {
    fn still(at: Point<Pixels>) -> Self {
        Self {
            from: at,
            to: at,
            started: Instant::now(),
            duration: Duration::ZERO,
        }
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.;
        }
        (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32())
            .min(1.)
    }

    fn at(&self, now: Instant) -> Point<Pixels> {
        let t = self.progress(now);
        // Ease out cubic: fast start, gentle landing.
        let eased = 1. - (1. - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.progress(now) < 1.
    }
}

/// A press on a row that has not moved far enough to be a drag yet.
struct Press {
    index: usize,
    at: Point<Pixels>,
}

struct Drag {
    /// The dragged row and the rows nested under it.
    block: Vec<RuleRow>,
    /// Every other row, in order.
    rest: Vec<RuleRow>,
    /// The pointer relative to the dragged row's top-left corner when the drag started.
    grab: Point<Pixels>,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    /// Where in `rest` the block lands, and at which depth.
    slot: usize,
    depth: u8,
}

impl Drag {
    /// Lifts the row at `index`, and the rows nested under it, out of `rows`.
    fn new(rows: &[RuleRow], index: usize, pointer: Point<Pixels>) -> Option<Self> {
        let head = rows.get(index)?;
        let nested = if head.depth == 0 {
            rows[index + 1..]
                .iter()
                .take_while(|row| row.depth > 0)
                .count()
        } else {
            0
        };
        let mut rest = rows.to_vec();
        let block: Vec<RuleRow> = rest.drain(index..=index + nested).collect();
        let mut drag = Self {
            block,
            rest,
            grab: pointer - slot_point(index, head.depth),
            start: pointer,
            pointer,
            slot: index,
            depth: head.depth,
        };
        drag.aim();
        Some(drag)
    }

    /// Picks the landing slot and depth for the current pointer.
    fn aim(&mut self) {
        let top = self.pointer.y - self.grab.y;
        let slot = (top / RULE_ROW).round().max(0.) as usize;
        let mut slot = slot.min(self.rest.len());
        let dx = self.pointer.x - self.start.x;
        let base = self.block[0].depth;
        let wanted = if dx > NEST_THRESHOLD {
            1
        } else if dx < -NEST_THRESHOLD {
            0
        } else {
            base
        };
        // A row that carries nested rows stays on top, and the first row has nothing to nest in.
        let depth = if self.block.len() > 1 || slot == 0 {
            0
        } else {
            wanted
        };
        // A top-level row never lands between a row and the rows nested under it.
        if depth == 0 {
            while self.rest.get(slot).is_some_and(|row| row.depth > 0) {
                slot += 1;
            }
        }
        self.slot = slot;
        self.depth = depth;
    }

    /// The rows in the order they would have if the block landed now.
    fn arrangement(&self) -> Vec<RuleRow> {
        let mut rows = Vec::with_capacity(self.rest.len() + self.block.len());
        rows.extend_from_slice(&self.rest[..self.slot]);
        let mut head = self.block[0].clone();
        head.depth = self.depth;
        rows.push(head);
        rows.extend_from_slice(&self.block[1..]);
        rows.extend_from_slice(&self.rest[self.slot..]);
        rows
    }
}

/// The top-left corner of the row at `index` drawn at `depth`.
fn slot_point(index: usize, depth: u8) -> Point<Pixels> {
    point(RULE_INDENT * f32::from(depth), RULE_ROW * index as f32)
}

impl RuleRows {
    pub fn new(rows: Vec<RuleRow>, cx: &mut Context<Self>) -> Self {
        let motion = rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id, Motion::still(slot_point(index, row.depth))))
            .collect();
        Self {
            rows,
            motion,
            press: None,
            drag: None,
            origin: Rc::default(),
            selected: 0,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Replaces the rows, for example with the labels of another language.
    pub fn set_rows(&mut self, rows: Vec<RuleRow>, cx: &mut Context<Self>) {
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        self.rows = rows;
        self.retarget(cx);
    }

    fn select(&mut self, delta: isize, cx: &mut Context<Self>) {
        let last = self.rows.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        cx.notify();
    }

    /// Moves the selected row one place up or down, among the top-level rows.
    fn move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        let target = self.selected.saturating_add_signed(delta);
        if target == self.selected || target >= self.rows.len() {
            return;
        }
        self.rows.swap(self.selected, target);
        self.selected = target;
        self.retarget(cx);
        cx.emit(Reordered(self.rows.clone()));
    }

    /// Starts dragging the row at `index` (and its nested rows) from `pointer`, relative to the
    /// list. Does nothing for an index past the end.
    fn begin_drag(&mut self, index: usize, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = Drag::new(&self.rows, index, pointer) else {
            return;
        };
        self.press = None;
        self.drag = Some(drag);
        self.retarget(cx);
    }

    /// Moves the dragged row to follow `pointer`, relative to the list.
    fn drag_to(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.pointer = pointer;
        drag.aim();
        self.retarget(cx);
    }

    /// Lands the dragged row where the ghost shows.
    fn drop_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.rows = drag.arrangement();
        if let Some(head) = drag.block.first() {
            self.selected = self
                .rows
                .iter()
                .position(|row| row.id == head.id)
                .unwrap_or(0);
        }
        self.retarget(cx);
        cx.emit(Reordered(self.rows.clone()));
    }

    /// Points every row's motion at where it belongs now. Dragged rows follow the pointer
    /// directly; the others start a slide when their slot changed.
    fn retarget(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let duration = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            SLIDE
        };
        let slide = |motion: &mut HashMap<u64, Motion>, id: u64, to: Point<Pixels>| {
            let entry = motion.entry(id).or_insert_with(|| Motion::still(to));
            if entry.to != to {
                *entry = Motion {
                    from: entry.at(now),
                    to,
                    started: now,
                    duration,
                };
            }
        };
        match &self.drag {
            Some(drag) => {
                // The block keeps its own shape under the pointer: nested rows stay indented
                // relative to the row that carries them.
                let head = drag.pointer - drag.grab;
                let base = drag.block[0].depth;
                for (offset, row) in drag.block.iter().enumerate() {
                    let at = head + slot_point(offset, row.depth - base);
                    self.motion.insert(row.id, Motion::still(at));
                }
                for (index, row) in drag.arrangement().iter().enumerate() {
                    if !drag.block.iter().any(|dragged| dragged.id == row.id) {
                        slide(&mut self.motion, row.id, slot_point(index, row.depth));
                    }
                }
                slide(&mut self.motion, GHOST, slot_point(drag.slot, drag.depth));
            }
            None => {
                for (index, row) in self.rows.iter().enumerate() {
                    slide(&mut self.motion, row.id, slot_point(index, row.depth));
                }
                self.motion.remove(&GHOST);
            }
        }
        cx.notify();
    }

    fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let pointer = position - self.origin.get();
        if self.drag.is_some() {
            self.drag_to(pointer, cx);
        } else if let Some(press) = &self.press {
            let moved = pointer - press.at;
            if moved.x.abs().max(moved.y.abs()) > DRAG_THRESHOLD {
                let (index, at) = (press.index, press.at);
                self.begin_drag(index, at, cx);
                self.drag_to(pointer, cx);
            }
        }
    }

    fn released(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        self.drop_drag(cx);
        cx.notify();
    }

    fn render_row(
        &self,
        index: usize,
        row: &RuleRow,
        at: Point<Pixels>,
        dragged: bool,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme::tokens(cx);
        let p = t.p;
        let ring = dragged || (focused && index == self.selected && self.drag.is_none());
        div()
            .id(("rule-row", row.id))
            .absolute()
            .left(at.x)
            .top(at.y)
            .right(px(0.) - at.x + RULE_INDENT * f32::from(row.depth))
            .h(RULE_ROW - GAP)
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .rounded(RADIUS)
            .border_1()
            .border_color(if ring { t.accent } else { p.hairline })
            .bg(if dragged { p.overlay } else { p.raised })
            .when(dragged, |row| row.shadow_lg())
            .cursor_grab()
            .text_size(TEXT_BASE)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    this.selected = index;
                    this.press = Some(Press {
                        index,
                        at: event.position - this.origin.get(),
                    });
                    cx.notify();
                }),
            )
            .child(div().text_color(p.faint).child("⋮⋮"))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(if row.depth > 0 { p.muted } else { p.text })
                    .child(row.label.clone()),
            )
    }
}

impl Render for RuleRows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let count = self.rows.len();
        let position = |id: u64| self.motion.get(&id).map(|motion| motion.at(now));
        if self.motion.values().any(|motion| motion.is_moving(now)) {
            window.request_animation_frame();
        }

        let accent = theme::tokens(cx).accent;
        let focused = self.focus.is_focused(window);
        let ghost = self.drag.as_ref().zip(position(GHOST)).map(|(drag, at)| {
            div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .right(px(0.))
                .h(RULE_ROW * drag.block.len() as f32 - GAP)
                .rounded(RADIUS)
                .border_1()
                .border_dashed()
                .border_color(accent)
        });
        // While dragging, the dragged rows paint last, above the rest. Presses only matter on
        // resting rows, whose index is their place in `rows`.
        let ordered: Vec<(usize, &RuleRow, bool)> = match &self.drag {
            Some(drag) => drag
                .rest
                .iter()
                .map(|row| (0, row, false))
                .chain(drag.block.iter().map(|row| (0, row, true)))
                .collect(),
            None => self
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| (index, row, false))
                .collect(),
        };
        let children: Vec<_> = ordered
            .into_iter()
            .filter_map(|(index, row, dragged)| {
                let at = position(row.id)?;
                Some(self.render_row(index, row, at, dragged, focused, cx))
            })
            .collect();

        let origin = self.origin.clone();
        let tracking = self.press.is_some() || self.drag.is_some();
        let entity = cx.entity();
        let tracker = canvas(
            move |bounds, _, _| origin.set(bounds.origin),
            move |_, _, window, _| {
                if !tracking {
                    return;
                }
                let moves = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moves.update(cx, |this, cx| this.pointer_moved(event.position, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        entity.update(cx, |this, cx| this.released(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.select(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.select(1, cx)))
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_selected(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_selected(1, cx)))
            .relative()
            .w_full()
            .h(RULE_ROW * count as f32)
            .child(tracker)
            .children(ghost)
            .children(children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows from `(depth)` pairs, labelled by their position.
    fn rows(depths: &[u8]) -> Vec<RuleRow> {
        depths
            .iter()
            .zip(0u64..)
            .map(|(depth, id)| RuleRow {
                id,
                label: id.to_string().into(),
                depth: *depth,
            })
            .collect()
    }

    /// Drags row `index` by `dx`, `dy` and returns the landed `(id, depth)` pairs.
    fn drag(rows: &[RuleRow], index: usize, dx: f32, dy: f32) -> Vec<(u64, u8)> {
        let from = point(px(10.), RULE_ROW * index as f32 + px(10.));
        let mut drag = Drag::new(rows, index, from).expect("the row exists");
        drag.pointer = from + point(px(dx), px(dy));
        drag.aim();
        drag.arrangement()
            .iter()
            .map(|row| (row.id, row.depth))
            .collect()
    }

    #[test]
    fn dragging_down_reorders() {
        let landed = drag(&rows(&[0, 0, 0, 0]), 0, 0., RULE_ROW.as_f32() * 2.);
        assert_eq!(landed, [(1, 0), (2, 0), (0, 0), (3, 0)]);
    }

    #[test]
    fn dragging_right_nests_under_the_row_above() {
        let landed = drag(&rows(&[0, 0, 0]), 2, 40., 0.);
        assert_eq!(landed, [(0, 0), (1, 0), (2, 1)]);
    }

    #[test]
    fn dragging_left_lifts_a_nested_row() {
        let landed = drag(&rows(&[0, 1, 1, 0]), 2, -40., 0.);
        assert_eq!(landed, [(0, 0), (1, 1), (2, 0), (3, 0)]);
    }

    #[test]
    fn the_first_row_cannot_nest() {
        let landed = drag(&rows(&[0, 0]), 0, 40., 0.);
        assert_eq!(landed, [(0, 0), (1, 0)]);
    }

    #[test]
    fn a_row_carries_its_nested_rows_and_stays_on_top() {
        let landed = drag(&rows(&[0, 1, 0, 0]), 0, 40., RULE_ROW.as_f32() * 2.);
        assert_eq!(landed, [(2, 0), (3, 0), (0, 0), (1, 1)]);
    }

    #[test]
    fn a_top_level_row_skips_past_nested_rows() {
        // Row 3 dropped between row 0 and its nested row 1 lands after row 1 instead.
        let landed = drag(&rows(&[0, 1, 0, 0]), 3, 0., -RULE_ROW.as_f32() * 2.);
        assert_eq!(landed, [(0, 0), (1, 1), (3, 0), (2, 0)]);
    }
}

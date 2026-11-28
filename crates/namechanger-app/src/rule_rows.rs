//! Moving rule rows by hand: drag a row to move it, drag a change onto another part to nest
//! it there, drag it left to lift it to Whole name. A part carries its changes along. While a
//! row is dragged the others slide to their new places and a ghost shows where it lands.
//!
//! [`Drag`] is the pure part: it knows what each row may do from its [`Role`] and picks the
//! landing slot. [`Slides`] animates rows to new places: the view lays rows out where they
//! belong and draws each one at that place plus its [`Slides::offset`], which eases to zero.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{Pixels, Point, point, px};

use crate::editor::model::{Line, Role, RowId};
use crate::theme::{RULE_INDENT, RULE_ROW};

/// How long a row takes to slide to its new place.
pub const SLIDE: Duration = Duration::from_millis(120);
/// How far the pointer moves before a press becomes a drag.
pub const DRAG_THRESHOLD: Pixels = px(4.);
/// How far left the pointer moves to lift a change to Whole name.
const LIFT_THRESHOLD: Pixels = RULE_INDENT;
/// The slide key of the landing ghost; row ids are smaller.
pub const GHOST: RowId = RowId::MAX;

/// The top-left corner of the collapsed row at `index` drawn at `depth`.
pub fn slot_point(index: usize, depth: u8) -> Point<Pixels> {
    point(RULE_INDENT * f32::from(depth), RULE_ROW * index as f32)
}

/// A slide from an offset back to the row's laid-out place, eased.
#[derive(Clone, Copy)]
struct Motion {
    from: Point<Pixels>,
    started: Instant,
    duration: Duration,
}

impl Motion {
    fn offset(&self, now: Instant) -> Point<Pixels> {
        if self.duration.is_zero() {
            return Point::default();
        }
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32())
        .min(1.);
        // Ease out cubic: fast start, gentle landing.
        let left = (1. - t).powi(3);
        self.from * left
    }

    fn is_moving(&self, now: Instant) -> bool {
        !self.duration.is_zero() && now.saturating_duration_since(self.started) < self.duration
    }
}

/// Where every row was laid out last, and the slides of rows that moved since.
#[derive(Default)]
pub struct Slides {
    at: HashMap<RowId, Point<Pixels>>,
    motion: HashMap<RowId, Motion>,
}

impl Slides {
    /// Takes the places rows are laid out at now. A row whose place changed slides there from
    /// where it was drawn; a new row appears in place. Rows not listed are forgotten.
    pub fn layout(
        &mut self,
        places: impl IntoIterator<Item = (RowId, Point<Pixels>)>,
        duration: Duration,
    ) {
        let now = Instant::now();
        let mut at = HashMap::with_capacity(self.at.len());
        for (id, place) in places {
            if let Some(old) = self.at.get(&id)
                && *old != place
            {
                let drawn = *old + self.offset(id, now);
                if duration.is_zero() {
                    self.motion.remove(&id);
                } else {
                    self.motion.insert(
                        id,
                        Motion {
                            from: drawn - place,
                            started: now,
                            duration,
                        },
                    );
                }
            }
            at.insert(id, place);
        }
        self.motion.retain(|id, _| at.contains_key(id));
        self.at = at;
    }

    /// Places a row without a slide, for rows that follow the pointer.
    pub fn pin(&mut self, id: RowId, place: Point<Pixels>) {
        self.motion.remove(&id);
        self.at.insert(id, place);
    }

    /// Where a row is drawn relative to its laid-out place.
    pub fn offset(&self, id: RowId, now: Instant) -> Point<Pixels> {
        self.motion
            .get(&id)
            .map_or_else(Point::default, |motion| motion.offset(now))
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.motion.values().any(|motion| motion.is_moving(now))
    }
}

/// A press on a row that has not moved far enough to be a drag yet.
pub struct Press {
    pub index: usize,
    pub at: Point<Pixels>,
    /// Where the row was drawn when pressed, relative to the list.
    pub row: Point<Pixels>,
}

pub struct Drag {
    /// The dragged row and, for a part, the changes under it.
    block: Vec<Line>,
    /// Every other row, in order.
    rest: Vec<Line>,
    /// The pointer relative to the dragged row's top-left corner when the drag started.
    grab: Point<Pixels>,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    /// Where in `rest` the block lands, and at which depth.
    slot: usize,
    depth: u8,
}

impl Drag {
    /// Lifts the row at `index`, and a part's changes, out of `lines`. `None` for rows that
    /// stay put (the header and the Extension). `row` is where the row was drawn.
    pub fn new(
        lines: &[Line],
        index: usize,
        pointer: Point<Pixels>,
        row: Point<Pixels>,
    ) -> Option<Self> {
        let head = lines.get(index)?;
        if !head.role.moves() {
            return None;
        }
        let nested = if head.role.is_change() {
            0
        } else {
            lines[index + 1..]
                .iter()
                .take_while(|line| line.role.is_change())
                .count()
        };
        let mut rest = lines.to_vec();
        let block: Vec<Line> = rest.drain(index..=index + nested).collect();
        let mut drag = Self {
            block,
            rest,
            grab: pointer - row,
            start: pointer,
            pointer,
            slot: index,
            depth: head.depth,
        };
        drag.aim();
        Some(drag)
    }

    pub fn block(&self) -> &[Line] {
        &self.block
    }

    pub fn is_dragged(&self, id: RowId) -> bool {
        self.block.iter().any(|line| line.id == id)
    }

    /// Where the dragged block's first row is drawn, relative to the list.
    pub fn head(&self) -> Point<Pixels> {
        self.pointer - self.grab
    }

    /// Where the ghost goes, relative to the list.
    pub fn ghost(&self) -> Point<Pixels> {
        slot_point(self.slot, self.depth)
    }

    /// Follows the pointer, relative to the list.
    pub fn move_to(&mut self, pointer: Point<Pixels>) {
        self.pointer = pointer;
        self.aim();
    }

    fn index_of(&self, role: Role) -> usize {
        self.rest
            .iter()
            .position(|line| line.role == role)
            .unwrap_or(self.rest.len())
    }

    /// Picks the landing slot and depth for the current pointer.
    fn aim(&mut self) {
        let top = self.pointer.y - self.grab.y;
        let nearest = ((top / RULE_ROW).round().max(0.) as usize).min(self.rest.len());
        let header = self.index_of(Role::Header);
        let extension = self.index_of(Role::Extension);
        let head = self.block[0].role;
        let lifting = self.pointer.x - self.start.x < -LIFT_THRESHOLD;
        let (slot, depth) = match head {
            // Parts stay in the stem, above Whole name, and never land between a part and
            // its changes.
            Role::Part | Role::Original => {
                let mut slot = nearest.min(header);
                while self
                    .rest
                    .get(slot)
                    .is_some_and(|line| line.role.is_change())
                {
                    slot += 1;
                }
                (slot.min(header), 0)
            }
            // Make unique stays in Whole name.
            Role::MakeUnique => (nearest.clamp(header + 1, extension), 1),
            // Changes nest under whatever part or header is above; dragging left lifts them
            // to the top of Whole name.
            _ if lifting => (header + 1, 1),
            _ => (nearest.max(1), 1),
        };
        self.slot = slot;
        self.depth = depth;
    }

    /// The rows in the order they would have if the block landed now.
    pub fn arrangement(&self) -> Vec<Line> {
        let mut lines = Vec::with_capacity(self.rest.len() + self.block.len());
        lines.extend_from_slice(&self.rest[..self.slot]);
        let mut head = self.block[0];
        head.depth = self.depth;
        lines.push(head);
        lines.extend_from_slice(&self.block[1..]);
        lines.extend_from_slice(&self.rest[self.slot..]);
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::model::{Rules, WHOLE};
    use namechanger_core::rules::{TextCase, TextPart, Transform};
    use namechanger_core::{ChangeKind, PartKind};

    fn lower() -> ChangeKind {
        ChangeKind::Transform(Transform {
            case: TextCase::Lower,
        })
    }

    /// Text "a", Original with a change, Whole name with a change, Extension.
    fn rules() -> (Rules, [RowId; 4]) {
        let mut rules = Rules::default();
        let original = rules.lines()[0].id;
        let a = rules.insert_part(PartKind::Text(TextPart { text: "a".into() }), None);
        rules.move_by(a, true);
        let nested = rules.insert_change(lower(), Some(original));
        let whole = rules.insert_change(lower(), Some(WHOLE));
        (rules, [a, original, nested, whole])
    }

    /// Drags the row with `id` by `dx`, `dy` rows and lands it.
    fn drag(rules: &mut Rules, id: RowId, dx: f32, rows: f32) {
        let lines = rules.lines();
        let index = lines.iter().position(|l| l.id == id).expect("listed");
        let row = slot_point(index, lines[index].depth);
        let from = row + point(px(10.), px(10.));
        let mut drag = Drag::new(&lines, index, from, row).expect("the row moves");
        drag.move_to(from + point(px(dx), RULE_ROW * rows));
        let order: Vec<RowId> = drag.arrangement().iter().map(|l| l.id).collect();
        rules.arrange(&order);
    }

    #[test]
    fn dragging_a_part_down_matches_alt_down() {
        let (mut dragged, [a, ..]) = rules();
        let (mut keyed, _) = rules();
        // Original carries its change, so a lands two rows further down.
        drag(&mut dragged, a, 0., 2.);
        keyed.move_by(a, false);
        assert_eq!(dragged.to_list(), keyed.to_list());
    }

    #[test]
    fn dragging_a_change_left_matches_alt_left() {
        let (mut dragged, [_, _, nested, _]) = rules();
        let (mut keyed, _) = rules();
        drag(&mut dragged, nested, -40., 0.);
        keyed.lift(nested);
        assert_eq!(dragged.to_list(), keyed.to_list());
    }

    #[test]
    fn dragging_a_whole_name_change_up_onto_a_part_matches_alt_right() {
        let (mut dragged, [_, _, nested, whole]) = rules();
        let (mut keyed, _) = rules();
        // Up past the header: it lands after the Original's change, nested under Original.
        drag(&mut dragged, whole, 0., -1.);
        keyed.nest(whole);
        assert_eq!(dragged.to_list(), keyed.to_list());
        let _ = nested;
    }

    #[test]
    fn dragging_a_change_up_matches_alt_up() {
        let (mut dragged, [_, _, nested, _]) = rules();
        let (mut keyed, _) = rules();
        // From under Original to the end of part a, one row up.
        drag(&mut dragged, nested, 0., -1.);
        keyed.move_by(nested, true);
        assert_eq!(dragged.to_list(), keyed.to_list());
    }

    #[test]
    fn parts_stay_above_whole_name() {
        let (mut rules, [a, ..]) = rules();
        drag(&mut rules, a, 0., 10.);
        let lines = rules.lines();
        let at = |id| lines.iter().position(|l| l.id == id);
        assert!(at(a) < at(WHOLE));
    }

    #[test]
    fn fixed_rows_do_not_drag() {
        let (rules, _) = rules();
        let lines = rules.lines();
        let header = lines.iter().position(|l| l.id == WHOLE).expect("listed");
        assert!(Drag::new(&lines, header, Point::default(), Point::default()).is_none());
        assert!(Drag::new(&lines, lines.len() - 1, Point::default(), Point::default()).is_none());
    }

    #[test]
    fn slides_ease_back_to_the_new_place() {
        let mut slides = Slides::default();
        slides.layout([(1, point(px(0.), px(0.)))], SLIDE);
        slides.layout([(1, point(px(0.), px(40.)))], SLIDE);
        let now = Instant::now();
        assert!(slides.offset(1, now).y < px(0.));
        assert!(slides.is_moving(now));
        assert_eq!(slides.offset(1, now + SLIDE), Point::default());
    }
}

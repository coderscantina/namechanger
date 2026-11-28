//! The rule list as the editor shows it: every part and change carries a stable id, so a row
//! keeps its selection, its open editor and its slide while the list changes around it.
//!
//! The rows read like the name. Stem parts come first, each followed by its changes, then the
//! Whole name section with the changes for the composed stem, then the Extension part and its
//! changes, always last. [`Rules::lines`] gives that order; every edit keeps the core
//! invariants (one Original Name, one Extension last, Make unique only in Whole name).

use namechanger_core::rules::{ExtensionMode, ExtensionPart};
use namechanger_core::{Change, ChangeKind, Part, PartKind, RuleAt, RuleList};

pub type RowId = u64;

/// The id of the Whole name section header. Part and change ids start above it.
pub const WHOLE: RowId = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// Stem parts, then the Extension part last.
    parts: Vec<PartRow>,
    whole: Vec<ChangeRow>,
    next: RowId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    pub id: RowId,
    pub kind: PartKind,
    pub enabled: bool,
    pub changes: Vec<ChangeRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChangeRow {
    pub id: RowId,
    pub change: Change,
}

/// What a row is, for what it may do: parts and changes move, the Whole name header and the
/// Extension part stay where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Part,
    /// Original Name: moves and can be disabled, but never deleted or duplicated.
    Original,
    Extension,
    Header,
    Change,
    /// Make unique: a change that lives in Whole name only.
    MakeUnique,
}

impl Role {
    pub fn is_change(self) -> bool {
        matches!(self, Self::Change | Self::MakeUnique)
    }

    /// Whether the row can be dragged or moved with the keyboard.
    pub fn moves(self) -> bool {
        !matches!(self, Self::Extension | Self::Header)
    }
}

/// One row in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: RowId,
    pub role: Role,
    /// 0 for parts and the Whole name header, 1 for the changes under them.
    pub depth: u8,
}

/// Where a change lives. Containers in display order: the stem parts, Whole name, Extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Container {
    Part(usize),
    Whole,
}

/// A row by position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Part(usize),
    Change { part: usize, change: usize },
    Header,
    Whole(usize),
}

impl Default for Rules {
    fn default() -> Self {
        Self::from_list(&RuleList::default())
    }
}

impl Rules {
    /// Takes a core list, giving every row an id. Puts the Extension last and adds the
    /// Original Name or the Extension when the list lacks one.
    pub fn from_list(list: &RuleList) -> Self {
        let mut rules = Self {
            parts: Vec::new(),
            whole: Vec::new(),
            next: WHOLE + 1,
        };
        let mut extension = None;
        let mut original = false;
        for part in &list.parts {
            let row = PartRow {
                id: rules.take_id(),
                kind: part.kind.clone(),
                enabled: part.enabled,
                changes: Vec::new(),
            };
            let changes = part
                .changes
                .iter()
                .map(|change| rules.change_row(change.clone()))
                .collect();
            let row = PartRow { changes, ..row };
            match row.kind {
                PartKind::Extension(_) if extension.is_none() => extension = Some(row),
                PartKind::Extension(_) => {}
                PartKind::Original if original => {}
                PartKind::Original => {
                    original = true;
                    rules.parts.push(row);
                }
                _ => rules.parts.push(row),
            }
        }
        if !original {
            let id = rules.take_id();
            rules.parts.push(PartRow {
                id,
                kind: PartKind::Original,
                enabled: true,
                changes: Vec::new(),
            });
        }
        let extension = extension.unwrap_or_else(|| PartRow {
            id: rules.take_id(),
            kind: PartKind::Extension(ExtensionPart::keep()),
            enabled: true,
            changes: Vec::new(),
        });
        rules.parts.push(extension);
        rules.whole = list
            .whole
            .iter()
            .map(|change| rules.change_row(change.clone()))
            .collect();
        rules
    }

    /// The core list, in the order the rows show (Extension last, as core asks).
    pub fn to_list(&self) -> RuleList {
        RuleList {
            parts: self
                .parts
                .iter()
                .map(|row| Part {
                    kind: row.kind.clone(),
                    enabled: row.enabled,
                    changes: row.changes.iter().map(|c| c.change.clone()).collect(),
                })
                .collect(),
            whole: self.whole.iter().map(|c| c.change.clone()).collect(),
        }
    }

    fn take_id(&mut self) -> RowId {
        let id = self.next;
        self.next += 1;
        id
    }

    fn change_row(&mut self, change: Change) -> ChangeRow {
        ChangeRow {
            id: self.take_id(),
            change,
        }
    }

    fn extension(&self) -> usize {
        self.parts.len() - 1
    }

    /// Every row in display order.
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        let part = |lines: &mut Vec<Line>, row: &PartRow| {
            let role = match row.kind {
                PartKind::Original => Role::Original,
                PartKind::Extension(_) => Role::Extension,
                _ => Role::Part,
            };
            lines.push(Line {
                id: row.id,
                role,
                depth: 0,
            });
            lines.extend(row.changes.iter().map(change_line));
        };
        let (extension, stem) = self
            .parts
            .split_last()
            .expect("the Extension is always there");
        for row in stem {
            part(&mut lines, row);
        }
        lines.push(Line {
            id: WHOLE,
            role: Role::Header,
            depth: 0,
        });
        lines.extend(self.whole.iter().map(change_line));
        part(&mut lines, extension);
        lines
    }

    pub fn find(&self, id: RowId) -> Option<Place> {
        if id == WHOLE {
            return Some(Place::Header);
        }
        for (index, part) in self.parts.iter().enumerate() {
            if part.id == id {
                return Some(Place::Part(index));
            }
            if let Some(change) = part.changes.iter().position(|c| c.id == id) {
                return Some(Place::Change {
                    part: index,
                    change,
                });
            }
        }
        self.whole.iter().position(|c| c.id == id).map(Place::Whole)
    }

    pub fn role(&self, id: RowId) -> Option<Role> {
        self.lines()
            .into_iter()
            .find(|line| line.id == id)
            .map(|line| line.role)
    }

    pub fn part(&self, id: RowId) -> Option<&PartRow> {
        match self.find(id)? {
            Place::Part(index) => self.parts.get(index),
            _ => None,
        }
    }

    pub fn part_mut(&mut self, id: RowId) -> Option<&mut PartKind> {
        match self.find(id)? {
            Place::Part(index) => Some(&mut self.parts[index].kind),
            _ => None,
        }
    }

    pub fn change(&self, id: RowId) -> Option<&Change> {
        match self.find(id)? {
            Place::Change { part, change } => Some(&self.parts[part].changes[change].change),
            Place::Whole(index) => Some(&self.whole[index].change),
            _ => None,
        }
    }

    pub fn change_mut(&mut self, id: RowId) -> Option<&mut ChangeKind> {
        match self.find(id)? {
            Place::Change { part, change } => {
                Some(&mut self.parts[part].changes[change].change.kind)
            }
            Place::Whole(index) => Some(&mut self.whole[index].change.kind),
            _ => None,
        }
    }

    /// Whether the row is on. The header always is.
    pub fn enabled(&self, id: RowId) -> bool {
        match self.find(id) {
            Some(Place::Part(index)) => self.parts[index].enabled,
            Some(Place::Change { .. } | Place::Whole(_)) => {
                self.change(id).is_some_and(|change| change.enabled)
            }
            Some(Place::Header) | None => true,
        }
    }

    /// The row a core error points at.
    pub fn id_at(&self, at: RuleAt) -> Option<RowId> {
        match at {
            RuleAt::List => None,
            RuleAt::Part(part) => self.parts.get(part).map(|row| row.id),
            RuleAt::PartChange { part, change } => self
                .parts
                .get(part)
                .and_then(|row| row.changes.get(change))
                .map(|row| row.id),
            RuleAt::Whole(index) => self.whole.get(index).map(|row| row.id),
        }
    }

    // Edits. Each returns whether the list changed.

    /// Turns a row on or off. The header cannot be turned off.
    pub fn toggle(&mut self, id: RowId) -> bool {
        match self.find(id) {
            Some(Place::Part(index)) => {
                let part = &mut self.parts[index];
                part.enabled = !part.enabled;
                true
            }
            Some(Place::Change { part, change }) => {
                let change = &mut self.parts[part].changes[change].change;
                change.enabled = !change.enabled;
                true
            }
            Some(Place::Whole(index)) => {
                let change = &mut self.whole[index].change;
                change.enabled = !change.enabled;
                true
            }
            Some(Place::Header) | None => false,
        }
    }

    /// Sets whether a row is on, for Stop on a running hash.
    pub fn set_enabled(&mut self, id: RowId, enabled: bool) -> bool {
        self.enabled(id) != enabled && self.toggle(id)
    }

    /// Removes a row. Original Name, the Extension and the header stay. Returns the row to
    /// select next: the one that took its place, or the one above.
    pub fn remove(&mut self, id: RowId) -> Option<RowId> {
        let lines = self.lines();
        let at = lines.iter().position(|line| line.id == id)?;
        match self.find(id)? {
            Place::Part(index) => {
                if !matches!(
                    self.parts[index].kind,
                    PartKind::Original | PartKind::Extension(_)
                ) {
                    self.parts.remove(index);
                } else {
                    return None;
                }
            }
            Place::Change { part, change } => {
                self.parts[part].changes.remove(change);
            }
            Place::Whole(index) => {
                self.whole.remove(index);
            }
            Place::Header => return None,
        }
        let lines = self.lines();
        lines
            .get(at)
            .or_else(|| lines.get(at.saturating_sub(1)))
            .map(|line| line.id)
    }

    /// Copies a part with its changes, or a change, right below it. Original Name, the
    /// Extension, the header and Make unique have no copies.
    pub fn duplicate(&mut self, id: RowId) -> Option<RowId> {
        match self.find(id)? {
            Place::Part(index) => {
                let row = &self.parts[index];
                if matches!(row.kind, PartKind::Original | PartKind::Extension(_)) {
                    return None;
                }
                let (kind, enabled) = (row.kind.clone(), row.enabled);
                let changes: Vec<Change> = row.changes.iter().map(|c| c.change.clone()).collect();
                let new = PartRow {
                    id: self.take_id(),
                    kind,
                    enabled,
                    changes: changes.into_iter().map(|c| self.change_row(c)).collect(),
                };
                let id = new.id;
                self.parts.insert(index + 1, new);
                Some(id)
            }
            Place::Change { part, change } => {
                let copy = self.parts[part].changes[change].change.clone();
                let row = self.change_row(copy);
                let id = row.id;
                self.parts[part].changes.insert(change + 1, row);
                Some(id)
            }
            Place::Whole(index) => {
                let copy = self.whole[index].change.clone();
                if copy.kind == ChangeKind::MakeUnique {
                    return None;
                }
                let row = self.change_row(copy);
                let id = row.id;
                self.whole.insert(index + 1, row);
                Some(id)
            }
            Place::Header => None,
        }
    }

    /// Adds a part below the selected row's part, or at the end of the stem when the selection
    /// is in Whole name, on the Extension or missing.
    pub fn insert_part(&mut self, kind: PartKind, selected: Option<RowId>) -> RowId {
        let extension = self.extension();
        let at = match selected.and_then(|id| self.find(id)) {
            Some(Place::Part(index) | Place::Change { part: index, .. }) if index < extension => {
                index + 1
            }
            _ => extension,
        };
        let id = self.take_id();
        self.parts.insert(
            at,
            PartRow {
                id,
                kind,
                enabled: true,
                changes: Vec::new(),
            },
        );
        id
    }

    /// Adds a change at the selection: under the selected part (after its changes), after the
    /// selected change, at the top of Whole name when its header is selected, or at its end
    /// without a selection. Make unique
    /// always goes to Whole name, once; adding it again returns the one there.
    pub fn insert_change(&mut self, kind: ChangeKind, selected: Option<RowId>) -> RowId {
        if kind == ChangeKind::MakeUnique {
            if let Some(row) = self
                .whole
                .iter()
                .find(|row| row.change.kind == ChangeKind::MakeUnique)
            {
                return row.id;
            }
            let row = self.change_row(Change::new(kind));
            let id = row.id;
            self.whole.push(row);
            return id;
        }
        let row = self.change_row(Change::new(kind));
        let id = row.id;
        match selected.and_then(|id| self.find(id)) {
            Some(Place::Part(index)) => self.parts[index].changes.push(row),
            Some(Place::Change { part, change }) => {
                self.parts[part].changes.insert(change + 1, row);
            }
            Some(Place::Whole(index)) => self.whole.insert(index + 1, row),
            Some(Place::Header) => self.whole.insert(0, row),
            None => self.whole.push(row),
        }
        id
    }

    // Moves, by keyboard or by drag.

    fn containers(&self) -> Vec<Container> {
        let extension = self.extension();
        let mut containers: Vec<Container> = (0..extension).map(Container::Part).collect();
        containers.push(Container::Whole);
        containers.push(Container::Part(extension));
        containers
    }

    fn list_mut(&mut self, container: Container) -> &mut Vec<ChangeRow> {
        match container {
            Container::Part(index) => &mut self.parts[index].changes,
            Container::Whole => &mut self.whole,
        }
    }

    fn take_change(&mut self, id: RowId) -> Option<(Container, usize, ChangeRow)> {
        let (container, index) = match self.find(id)? {
            Place::Change { part, change } => (Container::Part(part), change),
            Place::Whole(index) => (Container::Whole, index),
            _ => return None,
        };
        let row = self.list_mut(container).remove(index);
        Some((container, index, row))
    }

    /// Moves a row one place up or down. A part swaps with its neighbour in the stem and takes
    /// its changes along. A change steps past its neighbour, and at the end of its part
    /// moves on into the part, Whole name or Extension next to it.
    pub fn move_by(&mut self, id: RowId, up: bool) -> bool {
        match self.find(id) {
            Some(Place::Part(index)) => {
                let extension = self.extension();
                let target = if up {
                    index.checked_sub(1)
                } else {
                    Some(index + 1)
                };
                match target {
                    Some(target) if index < extension && target < extension => {
                        self.parts.swap(index, target);
                        true
                    }
                    _ => false,
                }
            }
            Some(Place::Change { .. } | Place::Whole(_)) => {
                let containers = self.containers();
                let Some((container, index, row)) = self.take_change(id) else {
                    return false;
                };
                let unique = row.change.kind == ChangeKind::MakeUnique;
                let k = containers
                    .iter()
                    .position(|c| *c == container)
                    .expect("the change came from one of them");
                let len = self.list_mut(container).len();
                let target = if up && index > 0 {
                    Some((container, index - 1))
                } else if !up && index < len {
                    Some((container, index + 1))
                } else if up && k > 0 {
                    let previous = containers[k - 1];
                    Some((previous, self.list_mut(previous).len()))
                } else if !up && k + 1 < containers.len() {
                    Some((containers[k + 1], 0))
                } else {
                    None
                };
                let target = target.filter(|(to, _)| !unique || *to == Container::Whole);
                let (to, at) = target.unwrap_or((container, index));
                self.list_mut(to).insert(at, row);
                target.is_some()
            }
            Some(Place::Header) | None => false,
        }
    }

    /// Nests a Whole name change under the last stem part, the part right above the section.
    pub fn nest(&mut self, id: RowId) -> bool {
        let Some(Place::Whole(_)) = self.find(id) else {
            return false;
        };
        if self
            .change(id)
            .is_some_and(|c| c.kind == ChangeKind::MakeUnique)
        {
            return false;
        }
        let Some(last) = self.extension().checked_sub(1) else {
            return false;
        };
        let Some((_, _, row)) = self.take_change(id) else {
            return false;
        };
        self.parts[last].changes.push(row);
        true
    }

    /// Lifts a change out of its part to the top of Whole name.
    pub fn lift(&mut self, id: RowId) -> bool {
        let Some(Place::Change { .. }) = self.find(id) else {
            return false;
        };
        let Some((_, _, row)) = self.take_change(id) else {
            return false;
        };
        self.whole.insert(0, row);
        true
    }

    /// Puts the rows in a dragged order: parts in the order given (the Extension last), each
    /// change under the part or header above it. Ids the list lacks are skipped and rows
    /// missing from `order` stay at the end of their place, so a stale order cannot lose rows.
    pub fn arrange(&mut self, order: &[RowId]) -> bool {
        let before = self.clone();
        let extension_id = self.parts[self.extension()].id;
        let mut parts: Vec<PartRow> = Vec::with_capacity(self.parts.len());
        let mut whole: Vec<ChangeRow> = Vec::new();
        let mut pool_parts: Vec<PartRow> = std::mem::take(&mut self.parts)
            .into_iter()
            .map(|mut part| {
                part.changes.clear();
                part
            })
            .collect();
        let mut pool_changes: Vec<ChangeRow> = before
            .parts
            .iter()
            .flat_map(|part| part.changes.iter().cloned())
            .chain(before.whole.iter().cloned())
            .collect();
        // Where the next change goes.
        enum Target {
            Part(usize),
            Extension,
            Whole,
        }
        let mut current = Target::Whole;
        let mut extension = None;
        for &id in order {
            if id == WHOLE {
                current = Target::Whole;
            } else if let Some(at) = pool_parts.iter().position(|part| part.id == id) {
                let part = pool_parts.remove(at);
                if part.id == extension_id {
                    extension = Some(part);
                    current = Target::Extension;
                } else {
                    parts.push(part);
                    current = Target::Part(parts.len() - 1);
                }
            } else if let Some(at) = pool_changes.iter().position(|change| change.id == id) {
                let row = pool_changes.remove(at);
                let unique = row.change.kind == ChangeKind::MakeUnique;
                match (&current, extension.as_mut()) {
                    (Target::Extension, Some(extension)) if !unique => extension.changes.push(row),
                    (Target::Part(index), _) if !unique => parts[*index].changes.push(row),
                    _ => whole.push(row),
                }
            }
        }
        // Rows the order left out keep their place as well as they can.
        for part in pool_parts {
            if part.id == extension_id {
                extension = Some(part);
            } else {
                parts.push(part);
            }
        }
        for row in pool_changes {
            let home = before
                .parts
                .iter()
                .find(|p| p.changes.iter().any(|c| c.id == row.id));
            match home.and_then(|home| {
                parts
                    .iter_mut()
                    .chain(extension.as_mut())
                    .find(|p| p.id == home.id)
            }) {
                Some(part) => part.changes.push(row),
                None => whole.push(row),
            }
        }
        parts.extend(extension);
        self.parts = parts;
        self.whole = whole;
        *self != before
    }

    /// The list that composes only what `id` produces, up to and including it: a part with its
    /// changes up to `id`, or the whole stem with the Whole name changes up to `id`. The
    /// extension is removed so the stem is the name, except for rows of the Extension part,
    /// whose list keeps nothing but the extension.
    pub fn sample(&self, id: RowId) -> Option<RuleList> {
        let remove = || {
            Part::new(PartKind::Extension(ExtensionPart {
                mode: ExtensionMode::Remove,
                text: None,
            }))
        };
        let extension = self.extension();
        let part_list = |index: usize, upto: Option<usize>| {
            let row = &self.parts[index];
            let changes = row
                .changes
                .iter()
                .take(upto.map_or(row.changes.len(), |c| c + 1))
                .map(|c| c.change.clone())
                .collect();
            Part {
                kind: row.kind.clone(),
                enabled: true,
                changes,
            }
        };
        let list = match self.find(id)? {
            Place::Part(index) | Place::Change { part: index, .. } if index == extension => {
                let upto = match self.find(id)? {
                    Place::Change { change, .. } => Some(change),
                    _ => None,
                };
                let mut ext = part_list(index, upto);
                ext.enabled = true;
                RuleList {
                    parts: vec![ext],
                    whole: Vec::new(),
                }
            }
            Place::Part(index) => RuleList {
                parts: vec![part_list(index, None), remove()],
                whole: Vec::new(),
            },
            Place::Change { part, change } => RuleList {
                parts: vec![part_list(part, Some(change)), remove()],
                whole: Vec::new(),
            },
            Place::Header | Place::Whole(_) => {
                let upto = match self.find(id)? {
                    Place::Whole(index) => index + 1,
                    _ => self.whole.len(),
                };
                let mut list = self.to_list();
                list.parts.pop();
                list.parts.push(remove());
                list.whole.truncate(upto);
                list.whole.retain(|c| c.kind != ChangeKind::MakeUnique);
                list
            }
        };
        Some(list)
    }
}

fn change_line(row: &ChangeRow) -> Line {
    Line {
        id: row.id,
        role: if row.change.kind == ChangeKind::MakeUnique {
            Role::MakeUnique
        } else {
            Role::Change
        },
        depth: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use namechanger_core::rules::{TextCase, TextPart, Transform};

    fn text(value: &str) -> PartKind {
        PartKind::Text(TextPart { text: value.into() })
    }

    fn lower() -> ChangeKind {
        ChangeKind::Transform(Transform {
            case: TextCase::Lower,
        })
    }

    /// Text "a", Original, Text "b" with a change, Whole name with a change, Extension.
    fn sample() -> (Rules, [RowId; 5]) {
        let mut rules = Rules::default();
        let original = rules.lines()[0].id;
        let a = rules.insert_part(text("a"), None);
        rules.move_by(a, true);
        let b = rules.insert_part(text("b"), Some(original));
        let nested = rules.insert_change(lower(), Some(b));
        let whole = rules.insert_change(lower(), None);
        (rules, [a, original, b, nested, whole])
    }

    fn order(rules: &Rules) -> Vec<(RowId, u8)> {
        rules.lines().iter().map(|l| (l.id, l.depth)).collect()
    }

    #[test]
    fn lines_read_like_the_name() {
        let (rules, [a, original, b, nested, whole]) = sample();
        let extension = rules.parts.last().map(|p| p.id).unwrap_or_default();
        assert_eq!(
            order(&rules),
            [
                (a, 0),
                (original, 0),
                (b, 0),
                (nested, 1),
                (WHOLE, 0),
                (whole, 1),
                (extension, 0)
            ]
        );
        let list = rules.to_list();
        assert!(matches!(
            list.parts.last().map(|p| &p.kind),
            Some(PartKind::Extension(_))
        ));
        assert_eq!(list.parts[2].changes.len(), 1);
        assert_eq!(list.whole.len(), 1);
    }

    #[test]
    fn a_list_round_trips_and_gets_its_fixed_parts() {
        let (rules, _) = sample();
        let list = rules.to_list();
        assert_eq!(Rules::from_list(&list).to_list(), list);
        let bare = RuleList {
            parts: vec![Part::new(text("x"))],
            whole: Vec::new(),
        };
        let fixed = Rules::from_list(&bare).to_list();
        assert_eq!(fixed.parts.len(), 3);
        assert!(matches!(fixed.parts[2].kind, PartKind::Extension(_)));
    }

    #[test]
    fn changes_step_across_containers() {
        let (mut rules, [_, original, b, nested, whole]) = sample();
        // Down from the end of part b: into Whole name, above the change there.
        assert!(rules.move_by(nested, false));
        assert_eq!(rules.find(nested), Some(Place::Whole(0)));
        // Up again: back to the end of part b.
        assert!(rules.move_by(nested, true));
        assert_eq!(
            rules.find(nested),
            Some(Place::Change { part: 2, change: 0 })
        );
        // Up from the top of part b: to the end of Original.
        assert!(rules.move_by(nested, true));
        assert_eq!(
            rules.find(nested),
            Some(Place::Change { part: 1, change: 0 })
        );
        assert!(rules.part(original).is_some());
        // The Whole name change walks down into the Extension.
        assert!(rules.move_by(whole, false));
        assert_eq!(
            rules.find(whole),
            Some(Place::Change { part: 3, change: 0 })
        );
        assert!(!rules.move_by(whole, false));
        let _ = b;
    }

    #[test]
    fn parts_stay_in_the_stem() {
        let (mut rules, [a, _, b, _, _]) = sample();
        assert!(!rules.move_by(a, true));
        assert!(!rules.move_by(b, false), "the Extension stays last");
        assert!(rules.move_by(b, true));
        assert_eq!(rules.find(b), Some(Place::Part(1)));
    }

    #[test]
    fn make_unique_stays_in_whole_name_and_is_added_once() {
        let mut rules = Rules::default();
        let unique = rules.insert_change(ChangeKind::MakeUnique, None);
        assert_eq!(
            rules.insert_change(ChangeKind::MakeUnique, Some(unique)),
            unique
        );
        assert!(!rules.move_by(unique, true));
        assert!(!rules.move_by(unique, false));
        assert!(!rules.nest(unique));
        assert_eq!(rules.duplicate(unique), None);
    }

    #[test]
    fn nest_and_lift_are_inverse_at_the_section_edge() {
        let (mut rules, [_, _, b, nested, whole]) = sample();
        assert!(rules.lift(nested));
        assert_eq!(rules.find(nested), Some(Place::Whole(0)));
        assert!(rules.nest(whole));
        assert_eq!(
            rules.find(whole),
            Some(Place::Change { part: 2, change: 0 })
        );
        assert!(!rules.nest(b));
    }

    #[test]
    fn fixed_rows_cannot_be_removed() {
        let (mut rules, [a, original, _, nested, _]) = sample();
        let extension = rules.parts.last().map(|p| p.id).unwrap_or_default();
        assert_eq!(rules.remove(original), None);
        assert_eq!(rules.remove(extension), None);
        assert_eq!(rules.remove(WHOLE), None);
        assert_eq!(rules.remove(a), Some(original));
        assert!(rules.remove(nested).is_some());
        assert!(!rules.toggle(WHOLE));
        assert!(rules.toggle(original));
        assert!(!rules.enabled(original));
    }

    #[test]
    fn duplicates_land_below_with_new_ids() {
        let (mut rules, [_, _, b, _, _]) = sample();
        let copy = rules.duplicate(b).expect("a text part copies");
        assert_eq!(rules.find(copy), Some(Place::Part(3)));
        let ids: Vec<RowId> = rules.lines().iter().map(|l| l.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len());
    }

    #[test]
    fn insertion_follows_the_selection() {
        let (mut rules, [a, _, _, nested, whole]) = sample();
        let part = rules.insert_part(text("c"), Some(nested));
        assert_eq!(rules.find(part), Some(Place::Part(3)));
        let in_part = rules.insert_change(lower(), Some(a));
        assert_eq!(
            rules.find(in_part),
            Some(Place::Change { part: 0, change: 0 })
        );
        let in_whole = rules.insert_change(lower(), Some(WHOLE));
        assert_eq!(rules.find(in_whole), Some(Place::Whole(0)));
        let after = rules.insert_change(lower(), Some(whole));
        assert_eq!(rules.find(after), Some(Place::Whole(2)));
        let at_end = rules.insert_part(text("d"), Some(whole));
        assert_eq!(rules.find(at_end), Some(Place::Part(4)));
    }

    #[test]
    fn arrange_keeps_every_row_even_from_a_stale_order() {
        let (mut rules, [a, original, b, nested, whole]) = sample();
        let before: usize = rules.lines().len();
        assert!(rules.arrange(&[b, nested, original, WHOLE, whole]));
        assert_eq!(rules.lines().len(), before);
        assert_eq!(rules.find(b), Some(Place::Part(0)));
        assert_eq!(
            rules.find(a),
            Some(Place::Part(2)),
            "left out, so it goes to the end"
        );
        assert!(matches!(
            rules.parts.last().map(|p| &p.kind),
            Some(PartKind::Extension(_))
        ));
    }

    #[test]
    fn samples_compose_one_row() {
        let (rules, [a, _, _, nested, whole]) = sample();
        let list = rules.sample(a).expect("a part");
        assert_eq!(list.parts.len(), 2);
        let list = rules.sample(nested).expect("a change");
        assert_eq!(list.parts[0].changes.len(), 1);
        let list = rules.sample(whole).expect("a whole change");
        assert_eq!(list.whole.len(), 1);
        assert_eq!(list.parts.len(), rules.parts.len());
    }
}

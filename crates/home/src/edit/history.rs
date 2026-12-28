//! Only the live revision owns a complete project. An undo step holds the
//! displaced values. Swapping them back turns that same step into a redo.
//! Equal-length vectors can have many independent changed ranges, while an
//! insertion/deletion keeps a single splice between the common ends.
use super::*;
use std::mem::{swap, take};

#[derive(Clone)]
pub(super) struct Step {
    bound: usize,
    pub version: u64,
    pub label: String,
    edits: Vec<Change>,
}

#[derive(Clone)]
struct Span<T> {
    start: usize,
    count: usize,
    stored: Vec<T>,
}

impl<T> Span<T> {
    fn swap(&mut self, data: &mut Vec<T>) {
        let range = self.start..self.start + self.count;
        if self.count == self.stored.len() {
            data[range].swap_with_slice(&mut self.stored);
        } else {
            self.count = self.stored.len();
            self.stored = data.splice(range, take(&mut self.stored)).collect();
        }
    }
}

fn spans<T: PartialEq + Clone>(
    edits: &mut Vec<Change>,
    before: &[T],
    after: &[T],
    change: impl Fn(Span<T>) -> Change,
) {
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    if before.len() != after.len() {
        let end = before[start..]
            .iter()
            .rev()
            .zip(after[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        edits.push(change(Span {
            start,
            count: after.len() - end - start,
            stored: before[start..before.len() - end].to_vec(),
        }));
        return;
    }
    let mut i = start;
    while i < before.len() {
        let from = i;
        while i < before.len() && before[i] != after[i] {
            i += 1;
        }
        edits.push(change(Span {
            start: from,
            count: i - from,
            stored: before[from..i].to_vec(),
        }));
        while i < before.len() && before[i] == after[i] {
            i += 1;
        }
    }
}

#[derive(Clone)]
enum Change {
    Title(String),
    Units(bool),
    Next(Id),
    Sun(Sun),
    FloorCost(f64),
    PaintCost(f64),
    Pricing(Box<estimate::Pricing>),
    Scenarios(Span<estimate::Scenario>),
    Asset(String, Option<Box<Asset>>),
    Catalogue(Span<Item>),
    Materials(Span<Swatch>),
    Levels(Span<Level>),
    LevelName(usize, String),
    Elevation(usize, f64),
    Storey(usize, Storey),
    HideServices(usize, bool),
    Layers(usize, [Layer; 4]),
    Blueprint(usize, Option<Box<Blueprint>>),
    Walls(usize, Span<Wall>),
    Rooms(usize, Span<Room>),
    Items(usize, Span<Item>),
    Notes(usize, Span<Note>),
    Shots(usize, Span<scene::Shot>),
}

impl<T: Serialize> Span<T> {
    fn added(&self, data: &[T]) -> usize {
        storage::encoded_len(&data[self.start..self.start + self.count])
    }
}
impl Change {
    // Count the replacement in full, ignoring the displaced value. Allow
    // extra space for an optional field's name, separators and delimiters.
    fn growth(&self, p: &Project) -> usize {
        use storage::encoded_len;
        let size = match self {
            Self::Title(_) => encoded_len(&p.name),
            Self::Units(_)
            | Self::Next(_)
            | Self::FloorCost(_)
            | Self::PaintCost(_)
            | Self::Elevation(..) => 32,
            Self::Sun(_) => encoded_len(&p.sun),
            Self::Pricing(_) => encoded_len(&p.pricing),
            Self::Scenarios(s) => s.added(&p.cost_scenarios),
            Self::Asset(k, _) => encoded_len(&(k, p.assets.get(k))),
            Self::Catalogue(s) => s.added(&p.custom),
            Self::Materials(s) => s.added(&p.swatches),
            Self::Levels(s) => s.added(&p.levels),
            Self::LevelName(i, _) => encoded_len(&p.levels[*i].name),
            Self::HideServices(_, _) => 1,
            Self::Layers(i, _) => encoded_len(&p.levels[*i].layers),
            Self::Storey(i, _) => encoded_len(&p.levels[*i].storey),
            Self::Blueprint(i, _) => encoded_len(&p.levels[*i].blueprint),
            Self::Walls(i, s) => s.added(&p.levels[*i].walls),
            Self::Rooms(i, s) => s.added(&p.levels[*i].rooms),
            Self::Items(i, s) => s.added(&p.levels[*i].items),
            Self::Notes(i, s) => s.added(&p.levels[*i].notes),
            Self::Shots(i, s) => s.added(&p.levels[*i].shots),
        };
        size + 32
    }

    fn apply(&mut self, p: &mut Project) {
        match self {
            Self::Title(v) => swap(v, &mut p.name),
            Self::Units(v) => swap(v, &mut p.imperial),
            Self::Next(v) => swap(v, &mut p.next_id),
            Self::Sun(v) => swap(v, &mut p.sun),
            Self::FloorCost(v) => swap(v, &mut p.floor_cost),
            Self::PaintCost(v) => swap(v, &mut p.paint_cost),
            Self::Pricing(v) => swap(&mut **v, &mut p.pricing),
            Self::Scenarios(s) => s.swap(&mut p.cost_scenarios),
            Self::Asset(key, old) => {
                *old = if let Some(value) = old.take() {
                    p.assets.insert(key.clone(), *value)
                } else {
                    p.assets.remove(key)
                }
                .map(Box::new);
            }
            Self::Catalogue(s) => s.swap(&mut p.custom),
            Self::Materials(s) => s.swap(&mut p.swatches),
            Self::Levels(s) => s.swap(&mut p.levels),
            Self::LevelName(i, v) => swap(v, &mut p.levels[*i].name),
            Self::Elevation(i, v) => swap(v, &mut p.levels[*i].elevation),
            Self::HideServices(i, v) => swap(v, &mut p.levels[*i].services_hidden),
            Self::Layers(i, v) => swap(v, &mut p.levels[*i].layers),
            Self::Storey(i, v) => swap(v, &mut p.levels[*i].storey),
            Self::Blueprint(i, v) => {
                *v = std::mem::replace(&mut p.levels[*i].blueprint, v.take().map(|b| *b))
                    .map(Box::new);
            }
            Self::Walls(i, s) => s.swap(&mut p.levels[*i].walls),
            Self::Rooms(i, s) => s.swap(&mut p.levels[*i].rooms),
            Self::Items(i, s) => s.swap(&mut p.levels[*i].items),
            Self::Notes(i, s) => s.swap(&mut p.levels[*i].notes),
            Self::Shots(i, s) => s.swap(&mut p.levels[*i].shots),
        }
    }
}

impl Step {
    pub(super) fn between(previous: Entry, p: &Project) -> Self {
        // Exhaustive patterns force new project fields to be accounted for
        // here. FORMAT and the level IDs are invariants of the narrow path.
        let Project {
            version: format,
            name,
            imperial,
            next_id,
            sun,
            floor_cost,
            paint_cost,
            pricing,
            cost_scenarios,
            custom,
            swatches,
            assets,
            levels,
        } = previous.project;
        debug_assert_eq!(format, p.version);
        let mut edits = Vec::new();
        if name != p.name {
            edits.push(Change::Title(name));
        }
        if imperial != p.imperial {
            edits.push(Change::Units(imperial));
        }
        if next_id != p.next_id {
            edits.push(Change::Next(next_id));
        }
        if sun != p.sun {
            edits.push(Change::Sun(sun));
        }
        if floor_cost != p.floor_cost {
            edits.push(Change::FloorCost(floor_cost));
        }
        if paint_cost != p.paint_cost {
            edits.push(Change::PaintCost(paint_cost));
        }
        if pricing != p.pricing {
            edits.push(Change::Pricing(Box::new(pricing)));
        }
        spans(
            &mut edits,
            &cost_scenarios,
            &p.cost_scenarios,
            Change::Scenarios,
        );
        for key in p.assets.keys() {
            if !assets.contains_key(key) {
                edits.push(Change::Asset(key.clone(), None));
            }
        }
        for (key, value) in assets {
            if p.assets.get(&key) != Some(&value) {
                edits.push(Change::Asset(key, Some(Box::new(value))));
            }
        }
        spans(&mut edits, &custom, &p.custom, Change::Catalogue);
        spans(&mut edits, &swatches, &p.swatches, Change::Materials);
        if levels
            .iter()
            .map(|l| l.id)
            .ne(p.levels.iter().map(|l| l.id))
        {
            spans(&mut edits, &levels, &p.levels, Change::Levels);
        } else {
            for (i, (old, next)) in levels.into_iter().zip(&p.levels).enumerate() {
                let Level {
                    id: _,
                    name,
                    elevation,
                    storey,
                    services_hidden,
                    layers,
                    blueprint,
                    items,
                    rooms,
                    walls,
                    shots,
                    notes,
                } = old;
                if name != next.name {
                    edits.push(Change::LevelName(i, name));
                }
                if elevation != next.elevation {
                    edits.push(Change::Elevation(i, elevation));
                }
                if services_hidden != next.services_hidden {
                    edits.push(Change::HideServices(i, services_hidden));
                }
                if storey != next.storey {
                    edits.push(Change::Storey(i, storey));
                }
                if layers != next.layers {
                    edits.push(Change::Layers(i, layers));
                }
                if blueprint != next.blueprint {
                    edits.push(Change::Blueprint(i, blueprint.map(Box::new)));
                }
                spans(&mut edits, &walls, &next.walls, |s| Change::Walls(i, s));
                spans(&mut edits, &rooms, &next.rooms, |s| Change::Rooms(i, s));
                spans(&mut edits, &items, &next.items, |s| Change::Items(i, s));
                spans(&mut edits, &notes, &next.notes, |s| Change::Notes(i, s));
                spans(&mut edits, &shots, &next.shots, |s| Change::Shots(i, s));
            }
        }
        Self {
            bound: previous.bound,
            label: previous.label,
            version: previous.version,
            edits,
        }
    }

    pub(super) fn check_size(&self, p: &Project) -> Result<usize> {
        let mut bound = self.bound;
        for change in &self.edits {
            if bound > storage::JSON_LIMIT {
                break;
            }
            bound = bound.saturating_add(change.growth(p));
        }
        storage::checked_bound(p, bound)
    }
    pub(super) fn exchange(&mut self, head: &mut Entry) {
        swap(&mut self.bound, &mut head.bound);
        swap(&mut self.version, &mut head.version);
        swap(&mut self.label, &mut head.label);
        for edit in &mut self.edits {
            edit.apply(&mut head.project);
        }
    }
}

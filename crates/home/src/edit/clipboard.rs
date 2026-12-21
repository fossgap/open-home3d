//! A clipboard entry owns a small, editable part of one storey. Keep no
//! project path, blueprint, saved cameras or unrelated asset catalogue.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct Clipboard {
    contents: Level,
    detached: Vec<Detached>,
    assets: BTreeMap<String, Asset>,
}

#[derive(Clone)]
struct Detached {
    opening: Opening,
    center: Point,
    axis: Point,
}

struct Run {
    from: f64,
    to: f64,
    start: Point,
    end: Point,
    rooms: BTreeSet<Id>,
}

fn runs(w: &Wall, edges: &[RoomEdge]) -> Vec<Run> {
    let mut runs = edges
        .iter()
        .map(|edge| {
            let a = w.project(edge.a).0;
            let b = w.project(edge.b).0;
            let (start, end) = if a < b {
                (edge.a, edge.b)
            } else {
                (edge.b, edge.a)
            };
            Run {
                from: a.min(b),
                to: a.max(b),
                start,
                end,
                rooms: BTreeSet::from([edge.room]),
            }
        })
        .collect::<Vec<_>>();
    runs.sort_unstable_by(|a, b| a.from.total_cmp(&b.from));
    let mut merged = Vec::<Run>::new();
    for run in runs {
        if let Some(last) = merged.last_mut()
            && run.from <= last.to + JOIN
        {
            last.rooms.extend(run.rooms);
            if run.to > last.to {
                last.to = run.to;
                last.end = run.end;
            }
        } else {
            merged.push(run);
        }
    }
    merged
}

fn segment(w: &Wall, run: &Run) -> Result<Wall> {
    let mut piece = w.clone();
    if run.from <= JOIN && run.to >= w.length() - JOIN {
        return Ok(piece);
    }
    piece.a = run.start;
    piece.b = run.end;
    piece.height = w.height_at(run.from);
    piece.end_height = w.height_at(run.to);
    piece.arc = w.arc * (run.to - run.from) / w.length();
    piece
        .openings
        .retain(|o| o.range().1 > run.from + JOIN && o.range().0 < run.to - JOIN);
    for o in &mut piece.openings {
        o.offset -= run.from;
    }
    piece.validate().map_err(
        |_| "A fitting or short wall crosses the room boundary. Select the full wall too.",
    )?;
    Ok(piece)
}

fn axis(w: &Wall, offset: f64) -> Point {
    (w.point(offset + 0.1) - w.point(offset - 0.1)).normalize_or_zero()
}

impl Clipboard {
    pub fn copy(p: &Project, level: usize, ids: &[Id]) -> Result<Self> {
        Self::capture(p, level, ids, true)
    }

    /// Cutting only touches explicitly selected geometry, so surrounding
    /// rooms and any furniture inside a selected floor are never removed.
    pub fn cut(p: &mut Project, level: usize, ids: &[Id]) -> Result<Self> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        if l.rooms
            .iter()
            .any(|r| ids.contains(&r.id) && r.boundary.iter().any(|w| !ids.contains(w)))
        {
            return Err("Select the boundary walls of this room too.".into());
        }
        let clip = Self::capture(p, level, ids, false)?;
        p.delete_selection(level, ids)?;
        Ok(clip)
    }

    fn capture(p: &Project, level: usize, ids: &[Id], interior: bool) -> Result<Self> {
        let visible = p.for_display();
        let p = visible.as_ref();
        let l = p.levels.get(level).ok_or("Unknown level")?;
        let ids = ids.iter().copied().collect::<BTreeSet<_>>();
        if ids.is_empty()
            || ids
                .iter()
                .any(|&id| l.layer(id).is_none_or(|k| l.layers[k].hidden))
        {
            return Err("Select visible objects to copy".into());
        }
        let mut contents = Level::new(l.id, "", 0.);
        contents.rooms = l
            .rooms
            .iter()
            .filter(|r| {
                ids.contains(&r.id)
                    || !r.boundary.is_empty() && r.boundary.iter().all(|w| ids.contains(w))
            })
            .cloned()
            .collect();
        let in_room = |p| {
            interior
                && contents
                    .rooms
                    .iter()
                    .any(|r| ids.contains(&r.id) && r.contains(p))
        };
        if !l.layers[1].hidden {
            let chosen = |i: &Item| ids.contains(&i.id) || in_room(i.pos);
            let groups = l
                .items
                .iter()
                .filter(|i| chosen(i))
                .filter_map(|i| i.group)
                .collect::<BTreeSet<_>>();
            contents.items = l
                .items
                .iter()
                .filter(|i| chosen(i) || i.group.is_some_and(|g| groups.contains(&g)))
                .cloned()
                .collect();
        }
        if !l.layers[2].hidden {
            contents.notes = l
                .notes
                .iter()
                .filter(|n| ids.contains(&n.id) || in_room(n.pos) && n.end.is_none_or(in_room))
                .cloned()
                .collect();
        }
        let edges = l.room_spans(&contents.rooms)?;
        let mut next = p.next_id;
        let mut detached = vec![];
        for w in &l.walls {
            if ids.contains(&w.id) {
                contents.walls.push(w.clone());
                continue;
            }
            let mut attached = BTreeSet::new();
            if let Some(parts) = edges.get(&w.id) {
                for (idx, run) in runs(w, parts).iter().enumerate() {
                    let mut piece = segment(w, run)?;
                    if idx > 0 {
                        piece.id = next;
                        next += 1;
                    }
                    // Distant rooms can share a single original wall. Each
                    // disconnected stretch only belongs to rooms it touches.
                    for r in &mut contents.rooms {
                        if idx == 0 {
                            r.boundary.retain(|&id| id != w.id);
                        }
                        if run.rooms.contains(&r.id) {
                            r.boundary.push(piece.id);
                            if w.id != piece.id {
                                r.copy_wall_finishes(w.id, piece.id);
                            }
                        }
                    }
                    attached.extend(piece.openings.iter().map(|o| o.id));
                    contents.walls.push(piece);
                }
            }
            for o in &w.openings {
                if ids.contains(&o.id) && !attached.contains(&o.id) {
                    detached.push(Detached {
                        opening: o.clone(),
                        center: w.point(o.offset),
                        axis: axis(w, o.offset),
                    });
                }
            }
        }
        for room in &mut contents.rooms {
            room.keep_boundary_finishes();
        }
        if contents
            .rooms
            .iter()
            .flat_map(|r| &r.boundary)
            .any(|&id| contents.wall(id).is_none())
        {
            return Err("Select the boundary walls of this room too.".into());
        }
        let mut keys = contents.asset_keys();
        for d in &detached {
            if let Some(s) = &d.opening.finish {
                keys.extend(s.asset_keys());
            }
            if let Some(i) = &d.opening.source {
                keys.extend(i.asset_keys());
            }
        }
        let mut assets = BTreeMap::new();
        for key in keys {
            assets.insert(
                key.clone(),
                p.assets.get(key).ok_or("Missing source asset.")?.clone(),
            );
        }
        Ok(Self {
            contents,
            detached,
            assets,
        })
    }

    pub fn has_structure(&self) -> bool {
        !self.contents.rooms.is_empty() || !self.contents.walls.is_empty()
    }

    /// The editor can nudge a chair, but a second room needs its own space.
    /// Keep source coordinates on a blank level for registered floor plans.
    pub fn suggested_offset(&self, destination: &Level) -> Point {
        if destination.ids().nth(1).is_none() {
            return Point::ZERO;
        }
        if !self.has_structure() {
            return Point::splat(300.);
        }
        let (lo, hi) = self.contents.bounds();
        let (a, b) = destination.bounds();
        let margin = destination
            .walls
            .iter()
            .chain(&self.contents.walls)
            .map(|w| w.thickness)
            .fold(0., f64::max)
            + 300.;
        if lo.x > b.x + margin || hi.x < a.x - margin || lo.y > b.y + margin || hi.y < a.y - margin
        {
            return Point::ZERO;
        }
        [
            pt(b.x + margin - lo.x, 0.),
            pt(a.x - margin - hi.x, 0.),
            pt(0., b.y + margin - lo.y),
            pt(0., a.y - margin - hi.y),
        ]
        .into_iter()
        .find(|&d| valid(lo + d) && valid(hi + d))
        .unwrap_or(Point::ZERO)
    }

    pub fn paste(&self, p: &mut Project, level: usize, delta: Point) -> Result<Vec<Id>> {
        self.paste_on(p, level, delta, None)
    }

    /// Use a specific destination wall for loose openings when requested.
    /// Keep even IDs, assets and previously inserted cuts unchanged on error.
    pub fn paste_on(
        &self,
        p: &mut Project,
        level: usize,
        delta: Point,
        target: Option<Id>,
    ) -> Result<Vec<Id>> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        let needs = [
            self.has_structure() || !self.detached.is_empty(),
            !self.contents.items.is_empty(),
            !self.contents.notes.is_empty(),
        ];
        if needs
            .into_iter()
            .zip(&l.layers)
            .any(|(needed, layer)| needed && (layer.locked || layer.hidden))
        {
            return Err("Show and unlock the destination layer first".into());
        }
        let mut draft = p.clone();
        let mut block = self.contents.clone();
        draft.remap_level(&mut block)?;
        for (k, v) in &self.assets {
            draft.assets.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut result = vec![];
        for r in &mut block.rooms {
            for pt in r.vertices_mut() {
                *pt += delta;
            }
            result.push(r.id);
        }
        for w in &mut block.walls {
            w.locked = false;
            w.a += delta;
            w.b += delta;
            result.push(w.id);
        }
        for i in &mut block.items {
            i.locked = false;
            i.pos += delta;
            result.push(i.id);
        }
        for n in &mut block.notes {
            n.pos += delta;
            if let Some(end) = &mut n.end {
                *end += delta;
            }
            result.push(n.id);
        }
        let has_walls = !block.walls.is_empty();
        let l = &mut draft.levels[level];
        l.walls.extend(block.walls);
        l.rooms.extend(block.rooms);
        l.items.extend(block.items);
        l.notes.extend(block.notes);
        for detached in &self.detached {
            let id = draft.id();
            detached.install(&mut draft.levels[level], id, delta, target)?;
            result.push(id);
        }
        if has_walls {
            draft.detect_rooms(level)?;
            if result
                .iter()
                .any(|&id| draft.levels[level].layer(id).is_none())
            {
                return Err("The pasted walls would overlap another room.".into());
            }
        }
        draft.validate()?;
        *p = draft;
        Ok(result)
    }
}

impl Detached {
    fn slot(&self, w: &Wall, point: Point) -> Option<(f64, f64)> {
        let o = &self.opening;
        if w.locked || w.openings.len() >= 512 || o.height + o.sill > w.height.max(w.end_height) {
            return None;
        }
        let length = w.length();
        let wanted = w.project(point).0;
        let mut low = 0.;
        let mut high = length;
        if o.height + o.sill > w.height.min(w.end_height) {
            let at = length * (o.height + o.sill - w.height) / (w.end_height - w.height);
            if w.height < w.end_height {
                low = at;
            } else {
                high = at;
            }
        }
        let mut occupied = w.openings.iter().map(Opening::range).collect::<Vec<_>>();
        occupied.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut choices = Vec::new();
        let mut prev = low;
        for (start, end) in occupied.into_iter().chain([(high, high)]) {
            let spare = start.min(high) - prev - o.width;
            if spare >= 0. {
                // Leave a reveal where possible. Use the centre for a snug fit.
                let margin = (spare * 0.5).min(100.);
                let min = prev + o.width / 2. + margin;
                let max = (start.min(high) - o.width / 2. - margin).max(min);
                let offset = wanted.clamp(min, max);
                choices.push((w.point(offset).distance(point), offset));
            }
            prev = prev.max(end);
        }
        choices.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn install(&self, l: &mut Level, id: Id, delta: Point, target: Option<Id>) -> Result<()> {
        if let Some(target) = target {
            l.editable(target)?;
        }
        let (w, offset) = l
            .walls
            .iter_mut()
            .filter(|w| target.is_none_or(|id| w.id == id))
            .filter_map(|w| self.slot(w, self.center + delta).map(|(d, x)| (d, w, x)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, w, x)| (w, x))
            .ok_or("Select an unlocked wall with space for this opening.")?;
        let mut opening = self.opening.clone();
        opening.id = id;
        opening.offset = offset;
        if axis(w, offset).dot(self.axis) < 0. {
            opening.flip = !opening.flip;
            if opening.joinery.original || opening.kind == OpeningKind::Door {
                opening.joinery.right = !opening.joinery.right;
            }
        }
        w.openings.push(opening);
        w.validate()
    }
}

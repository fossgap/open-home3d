//! A placed model may straddle a wall joint or several storeys. Project its
//! recess onto the intersected walls in world coordinates. Keep the model
//! once, with its own position and price, and derive cuts on demand.
use crate::{footprint::Pad, scene::Cell, *};
use std::collections::BTreeMap;

const EPS: f64 = 1e-5;

#[derive(Default, Debug, Clone, PartialEq)]
pub struct ThroughCuts {
    sections: BTreeMap<Id, Section>,
    pub(super) shafts: BTreeMap<Id, Vec<super::slabs::Shaft>>,
    voids: BTreeMap<Id, Vec<Region>>,
    across: BTreeMap<Id, Vec<(Pad, f64)>>,
    pub limited: bool,
}
#[derive(Default, Debug, Clone, PartialEq)]
struct Section {
    solid: Vec<Cell>,
    removed: Vec<Cell>,
    marks: Vec<(Id, OpeningKind, f64, f64)>,
}

impl Project {
    pub fn through_cuts(&self, level: &Level) -> ThroughCuts {
        ThroughCuts::build(level, self.levels.iter().filter(|l| !l.layers[1].hidden))
    }
    pub(crate) fn construction_cuts(&self, level: &Level) -> ThroughCuts {
        ThroughCuts::build(level, self.levels.iter())
    }
}
impl Level {
    pub fn through_cuts(&self) -> ThroughCuts {
        ThroughCuts::build(self, std::iter::once(self).filter(|l| !l.layers[1].hidden))
    }
}
impl ThroughCuts {
    fn build<'a>(destination: &Level, levels: impl Iterator<Item = &'a Level>) -> Self {
        let mut cuts = Self::default();
        let holes = destination.uncovered_voids();
        if !holes.is_empty() {
            cuts.voids.insert(destination.id, holes);
        }
        let mut budget = 8_000_000usize;
        let mut shaft_edges = 0;
        for l in levels {
            cuts.add_shafts(destination, l, &mut shaft_edges);
            for i in l.items.iter().filter(|i| i.mount.is_some()) {
                let mount = i.mount.as_ref().unwrap();
                let direction = Point::from_angle(i.angle.to_radians());
                let anchor = i.pos - direction.perp() * mount.shift(i.depth);
                let sill = i.elevation + l.elevation - destination.elevation;
                if sill + i.height <= EPS {
                    continue;
                }
                let limit = scene::MAX_VISITOR_HEIGHT + DOOR_CLEARANCE;
                if l.id != destination.id && sill < limit && sill + i.height > 35. {
                    cuts.across
                        .entry(destination.id)
                        .or_default()
                        .extend(i.frame_pads(sill, limit).into_iter().map(|pad| (pad, sill)));
                }
                for w in &destination.walls {
                    if budget == 0 {
                        cuts.limited = true;
                        return cuts;
                    }
                    budget -= 1;
                    if w.arc.abs() > 1e-6 || sill >= w.height.max(w.end_height) - EPS {
                        continue;
                    }
                    let axis = (w.b - w.a).normalize_or_zero();
                    let delta = anchor - w.a;
                    if direction.perp_dot(axis).abs() > 0.08
                        || axis.perp_dot(delta).abs()
                            >= (w.thickness + i.depth * mount.thickness) * 0.5 - EPS
                    {
                        continue;
                    }
                    let x = delta.dot(axis);
                    let width = direction.dot(axis) * i.width;
                    let a = x - width.abs() * 0.5;
                    let b = x + width.abs() * 0.5;
                    if b <= EPS || a >= w.length() - EPS {
                        continue;
                    }
                    let contour = if mount.profile.is_empty() {
                        rectangle(pt(x, sill + i.height * 0.5), pt(width.abs(), i.height), 0.)
                            .to_vec()
                    } else {
                        let scale = if mount.mirrored { -width } else { width };
                        mount
                            .profile
                            .iter()
                            .map(|p| pt(x + (p.x - 0.5) * scale, sill + (1. - p.y) * i.height))
                            .collect()
                    };
                    let section = cuts.sections.entry(w.id).or_insert_with(|| Section {
                        solid: scene::wall_cells(w),
                        ..Default::default()
                    });
                    let work = section.solid.len().saturating_mul(contour.len())
                        + contour.len() * contour.len();
                    if work > budget || section.solid.len() + section.removed.len() > 16384 {
                        cuts.limited = true;
                        return cuts;
                    }
                    budget -= work;
                    let start = section.removed.len();
                    let mut next = Vec::new();
                    for c in section.solid.drain(..) {
                        if c.right <= a + EPS
                            || c.left >= b - EPS
                            || c.top[0].max(c.top[1]) <= sill + EPS
                            || c.bottom.min(c.end_bottom) >= sill + i.height - EPS
                        {
                            next.push(c);
                        } else {
                            subtract(c, &contour, &mut next, &mut section.removed);
                        }
                    }
                    section.solid = next;
                    if section.removed.len() != start {
                        let strips = &section.removed[start..];
                        let start = strips.iter().map(|c| c.left).fold(b, f64::min);
                        let end = strips.iter().map(|c| c.right).fold(a, f64::max);
                        section.marks.push((i.id, mount.kind, start, end));
                    }
                }
            }
        }
        cuts.sections.retain(|_, s| !s.removed.is_empty());
        cuts
    }
    pub(crate) fn append(&mut self, other: Self) {
        self.sections.extend(other.sections);
        self.across.extend(other.across);
        self.shafts.extend(other.shafts);
        self.voids.extend(other.voids);
        self.limited |= other.limited;
    }
    pub(crate) fn voids(&self, l: &Level) -> &[Region] {
        self.voids.get(&l.id).map_or(&[], Vec::as_slice)
    }
    pub(crate) fn spanning(&self, level: Id) -> impl Iterator<Item = Pad> + '_ {
        self.spanning_below(level, 1800.)
    }
    pub(crate) fn spanning_below(
        &self,
        level: Id,
        clearance: f64,
    ) -> impl Iterator<Item = Pad> + '_ {
        self.across
            .get(&level)
            .into_iter()
            .flatten()
            .filter_map(move |&(pad, sill)| (sill < clearance).then_some(pad))
    }
    /// Visible gaps in plan, clipped to each segment of a spanning frame.
    /// The frame remains one selectable object on its floor of origin.
    pub fn plan_openings(&self, wall: Id) -> impl Iterator<Item = Opening> + '_ {
        self.sections
            .get(&wall)
            .into_iter()
            .flat_map(|s| &s.marks)
            .map(|&(id, kind, a, b)| {
                let symbol = if kind == OpeningKind::Window {
                    kind
                } else {
                    OpeningKind::Passage
                };
                let mut opening = Opening::new(id, symbol, (a + b) * 0.5);
                opening.width = b - a;
                opening
            })
    }
    pub fn affected(&self, wall: Id) -> bool {
        self.sections.contains_key(&wall)
    }
    pub fn cuts_for(&self, item: Id) -> impl Iterator<Item = Id> + '_ {
        self.sections
            .iter()
            .filter_map(move |(&id, s)| s.marks.iter().any(|m| m.0 == item).then_some(id))
    }
    pub fn cells(&self, w: &Wall) -> Vec<Cell> {
        self.sections
            .get(&w.id)
            .map_or_else(|| scene::wall_cells(w), |s| s.solid.clone())
    }
    pub(crate) fn split(&self, w: &Wall, boundaries: impl Iterator<Item = f64>) -> Vec<Cell> {
        let Some(section) = self.sections.get(&w.id) else {
            return vec![];
        };
        let breaks: Vec<_> = boundaries.collect();
        let mut output = vec![];
        for &c in &section.solid {
            let mut xs = vec![c.left, c.right];
            xs.extend(
                breaks
                    .iter()
                    .copied()
                    .filter(|&x| x > c.left && x < c.right),
            );
            order(&mut xs);
            output.extend(xs.windows(2).map(|xs| slice(c, xs[0], xs[1])));
        }
        output
    }
    pub(crate) fn removed(&self, w: &Wall, from: f64, to: f64) -> impl Iterator<Item = Cell> + '_ {
        self.sections
            .get(&w.id)
            .into_iter()
            .flat_map(|s| &s.removed)
            .filter_map(move |&c| {
                let (a, b) = (from.max(c.left), to.min(c.right));
                (b > a + EPS).then(|| slice(c, a, b))
            })
    }
}

fn order(xs: &mut Vec<f64>) {
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < EPS);
}
fn slice(c: Cell, left: f64, right: f64) -> Cell {
    let at = |x: f64, lo: f64, hi: f64| {
        if x == c.left {
            lo
        } else if x == c.right {
            hi
        } else {
            lo + (hi - lo) * ((x - c.left) / (c.right - c.left))
        }
    };
    Cell {
        left,
        right,
        bottom: at(left, c.bottom, c.end_bottom),
        end_bottom: at(right, c.bottom, c.end_bottom),
        top: [left, right].map(|x| at(x, c.top[0], c.top[1])),
    }
}
fn strip(c: Cell, contour: &[Point], xs: &mut Vec<f64>) {
    let bottom = [c.bottom, c.end_bottom];
    for line in super::bands(contour, c.left, c.right) {
        for edge in [bottom, c.top] {
            let (a, b) = (line[0] - edge[0], line[1] - edge[1]);
            if a * b < 0. {
                xs.push(c.left + (c.right - c.left) * a / (a - b));
            }
        }
    }
}

/// Split the trapezoid at vertices and at every crossing of a sloped
/// boundary. On each remaining strip, the vertical order is constant.
/// Removing from the remaining solid avoids double-counting shared glass.
fn subtract(cell: Cell, contour: &[Point], solid: &mut Vec<Cell>, removed: &mut Vec<Cell>) {
    let mut xs = vec![cell.left, cell.right];
    xs.extend(
        contour
            .iter()
            .map(|p| p.x)
            .filter(|&x| x > cell.left && x < cell.right),
    );
    order(&mut xs);
    let mut extra = Vec::new();
    for x in xs.windows(2) {
        strip(slice(cell, x[0], x[1]), contour, &mut extra);
    }
    xs.extend(extra);
    order(&mut xs);
    for x in xs.windows(2) {
        let c = slice(cell, x[0], x[1]);
        let mut lo = [c.bottom, c.end_bottom];
        let keep = |v: &mut Vec<Cell>, a: [f64; 2], b: [f64; 2]| {
            if b[0] > a[0] + EPS || b[1] > a[1] + EPS {
                v.push(Cell {
                    bottom: a[0],
                    end_bottom: a[1],
                    top: b,
                    ..c
                });
            }
        };
        for gap in super::bands(contour, c.left, c.right).chunks_exact(2) {
            let base = [0, 1].map(|i| gap[0][i].max(lo[i]).min(c.top[i]));
            let end = [0, 1].map(|i| gap[1][i].max(base[i]).min(c.top[i]));
            keep(solid, lo, base);
            keep(removed, base, end);
            lo = end;
        }
        keep(solid, lo, c.top);
    }
}

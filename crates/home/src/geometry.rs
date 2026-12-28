//! Planar faces are traced on centrelines, then inset to the finished faces.
use crate::{
    Id, Item, Level, OpeningKind, Point, Project, Result, Room, Stairway, ThroughCuts, Wall, pt,
};
use std::collections::{BTreeMap, HashSet};
mod measured;
mod rings;
pub use measured::measured_corner;
pub use rings::Region;
pub(crate) use rings::{disjoint, floor_regions, separate};
pub const JOIN: f64 = 0.5;

impl Wall {
    /// Does this drag carry an adjoining wall's endpoint along with it?
    pub fn moves_joint(&self, p: Point, endpoint: Option<bool>) -> bool {
        p.distance(self.a) <= JOIN && endpoint != Some(true)
            || p.distance(self.b) <= JOIN && endpoint != Some(false)
            || endpoint.is_none() && self.project(p).1 <= JOIN
    }
}

pub fn rotate(v: Point, radians: f64) -> Point {
    Point::from_angle(radians).rotate(v)
}
pub fn rectangle(center: Point, size: Point, radians: f64) -> [Point; 4] {
    [pt(-1., -1.), pt(1., -1.), pt(1., 1.), pt(-1., 1.)]
        .map(|s| center + rotate(s * size * 0.5, radians))
}
pub fn bounds(mut it: impl Iterator<Item = Point>) -> Option<(Point, Point)> {
    let first = it.next()?;
    Some(it.fold((first, first), |(a, b), p| (a.min(p), b.max(p))))
}
pub fn edges(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}
pub fn signed_area(p: &[Point]) -> f64 {
    edges(p).map(|(a, b)| a.perp_dot(b)).sum::<f64>() * 0.5
}
pub fn polygon_center(p: &[Point]) -> Point {
    let area = signed_area(p);
    if area.abs() < 1e-6 {
        return p.first().copied().unwrap_or_default();
    }
    edges(p)
        .map(|(a, b)| (a + b) * a.perp_dot(b))
        .sum::<Point>()
        / (6. * area)
}
pub fn inside(p: Point, polygon: &[Point]) -> bool {
    edges(polygon)
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
        })
        .count()
        % 2
        == 1
}
pub fn segment_projection(p: Point, a: Point, b: Point) -> (f64, f64) {
    let t = ((p - a).dot(b - a) / a.distance_squared(b).max(1e-12)).clamp(0., 1.);
    (t, p.distance(a.lerp(b, t)))
}
fn intersection(a: Point, b: Point, c: Point, d: Point) -> Option<(f64, f64)> {
    let cross = (b - a).perp_dot(d - c);
    if cross.abs() < 1e-7 {
        return None;
    }
    Some((
        (c - a).perp_dot(d - c) / cross,
        (c - a).perp_dot(b - a) / cross,
    ))
}
pub fn simple_polygon(p: &[Point]) -> bool {
    if p.len() < 3 || !p.iter().copied().all(crate::valid) || signed_area(p).abs() < 100. {
        return false;
    }
    for (i, (a, b)) in edges(p).enumerate() {
        if a.distance(b) < JOIN {
            return false;
        }
        for (j, (c, d)) in edges(p).enumerate().skip(i + 2) {
            if i == 0 && j + 1 == p.len() {
                continue;
            }
            if a.x.max(b.x) + JOIN < c.x.min(d.x)
                || c.x.max(d.x) + JOIN < a.x.min(b.x)
                || a.y.max(b.y) + JOIN < c.y.min(d.y)
                || c.y.max(d.y) + JOIN < a.y.min(b.y)
            {
                continue;
            }
            if intersection(a, b, c, d)
                .is_some_and(|(t, u)| (0.0..=1.).contains(&t) && (0.0..=1.).contains(&u))
                || [(a, c, d), (b, c, d), (c, a, b), (d, a, b)]
                    .iter()
                    .any(|&(p, v, w)| segment_projection(p, v, w).1 < JOIN)
            {
                return false;
            }
        }
    }
    true
}
pub fn snap(
    l: &Level,
    p: Point,
    from: Option<Point>,
    grid: f64,
    tolerance: f64,
    angle_lock: bool,
) -> Point {
    let mut q = if grid > 0. {
        (p / grid).round() * grid
    } else {
        p
    };
    if let Some(a) = from {
        let d = p - a;
        if angle_lock && d.length() > 0. {
            let step = std::f64::consts::FRAC_PI_4;
            let unit = Point::from_angle((d.to_angle() / step).round() * step);
            q = a + unit * d.length().round();
        } else {
            if d.x.abs() <= tolerance {
                q.x = a.x
            }
            if d.y.abs() <= tolerance {
                q.y = a.y
            }
        }
    }
    if let Some(q) = l
        .walls
        .iter()
        .flat_map(|w| [w.a, w.b])
        .filter(|v| v.distance(p) <= tolerance)
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    {
        return q;
    }
    if let Some((w, s, d)) = l.nearest_wall(q)
        && d <= tolerance
    {
        return w.point(s);
    }
    q
}

#[derive(Clone, Copy)]
struct Span {
    a: Point,
    b: Point,
    wall: Id,
    radius: f64,
}
#[derive(Clone, Copy)]
struct Edge {
    end: usize,
    id: Id,
    half: f64,
}
#[derive(Default)]
struct Network {
    coords: Vec<Point>,
    out: Vec<Vec<Edge>>,
    keys: BTreeMap<(i64, i64), Vec<usize>>,
}
impl Network {
    fn node(&mut self, p: Point) -> usize {
        let key = ((p.x / JOIN).round() as i64, (p.y / JOIN).round() as i64);
        for x in key.0 - 1..=key.0 + 1 {
            for y in key.1 - 1..=key.1 + 1 {
                if let Some(index) = self
                    .keys
                    .get(&(x, y))
                    .and_then(|v| v.iter().find(|&&i| self.coords[i].distance(p) <= JOIN))
                {
                    return *index;
                }
            }
        }
        let i = self.coords.len();
        self.coords.push(p);
        self.out.push(vec![]);
        self.keys.entry(key).or_default().push(i);
        i
    }
    /// At a tee the thick wall must finish at the outside face of its
    /// neighbour. Extending it by its own radius would create a solid
    /// spur behind the thinner wall, inside the adjacent room.
    fn trim_joints(&mut self, walls: &mut [Wall]) {
        for w in walls {
            if w.fitted_front {
                w.end_overlap = Some([0.; 2]);
                continue;
            }
            let axis = (w.b - w.a).normalize_or_zero();
            let mut caps = [1.0_f64; 2];
            for (end, p) in [w.a, w.b].into_iter().enumerate() {
                let node = self.node(p);
                for e in &self.out[node] {
                    if e.id == w.id || e.half * 2. >= w.thickness || e.half <= 2.5 {
                        continue;
                    }
                    let other = (self.coords[e.end] - p).normalize_or_zero();
                    let dot = other.dot(axis).abs();
                    if dot < 0.001 {
                        caps[end] = caps[end].min(e.half * 2. / w.thickness);
                    } else if dot > 0.99999 {
                        caps[end] = 0.;
                    }
                }
            }
            w.end_overlap = (caps != [1., 1.]).then_some(caps);
        }
    }

    fn build(walls: &[Wall]) -> Result<Self> {
        let segs: Vec<_> = walls
            .iter()
            .filter(|w| !w.fitted_front)
            .flat_map(|w| {
                w.spans().map(move |(a, b)| Span {
                    a,
                    b,
                    wall: w.id,
                    radius: w.thickness / 2.,
                })
            })
            .collect();
        Self::from_segments(segs, false)
    }
    fn from_segments(segs: Vec<Span>, even_odd: bool) -> Result<Self> {
        if segs.len() > 12000 {
            return Err("Too many wall segments to trace in one level".into());
        }
        let mut cuts = vec![vec![0., 1.]; segs.len()];
        // X sweep avoids testing pairs on opposite sides of a large home.
        let mut order: Vec<_> = (0..segs.len()).collect();
        order.sort_by(|&a, &b| {
            segs[a]
                .a
                .x
                .min(segs[a].b.x)
                .total_cmp(&segs[b].a.x.min(segs[b].b.x))
        });
        let mut count = 0;
        for (idx, &i) in order.iter().enumerate() {
            let Span { a, b, .. } = segs[i];
            for &j in &order[idx + 1..] {
                let Span { a: c, b: d, .. } = segs[j];
                if c.x.min(d.x) > a.x.max(b.x) + JOIN {
                    break;
                }
                if c.y.min(d.y) > a.y.max(b.y) + JOIN || c.y.max(d.y) < a.y.min(b.y) - JOIN {
                    continue;
                }
                if let Some((t, u)) = intersection(a, b, c, d) {
                    let eps = JOIN / a.distance(b);
                    let eps2 = JOIN / c.distance(d);
                    if t >= -eps && t <= 1. + eps && u >= -eps2 && u <= 1. + eps2 {
                        cuts[i].push(t.clamp(0., 1.));
                        cuts[j].push(u.clamp(0., 1.));
                        count += 2;
                    }
                } else {
                    for (p, s, e, k) in [(a, c, d, j), (b, c, d, j), (c, a, b, i), (d, a, b, i)] {
                        let (t, dist) = segment_projection(p, s, e);
                        if dist < JOIN {
                            cuts[k].push(t);
                            count += 1
                        }
                    }
                }
                if count > 100_000 {
                    return Err("Too many wall intersections".into());
                }
            }
        }
        let mut graph = Self::default();
        for (s, mut t) in segs.into_iter().zip(cuts) {
            t.sort_by(f64::total_cmp);
            for range in t.windows(2) {
                let a = graph.node(s.a.lerp(s.b, range[0]));
                let b = graph.node(s.a.lerp(s.b, range[1]));
                if a == b {
                    continue;
                }
                if graph.out[a].iter().any(|e| e.end == b) {
                    if even_odd {
                        // A contour may pass along a bridge twice to draw
                        // the inside boundary of a courtyard.
                        graph.out[a].retain(|e| e.end != b);
                        graph.out[b].retain(|e| e.end != a);
                    }
                    continue;
                }
                for (i, j) in [(a, b), (b, a)] {
                    graph.out[i].push(Edge {
                        end: j,
                        id: s.wall,
                        half: s.radius,
                    })
                }
            }
        }
        for (idx, out) in graph.out.iter_mut().enumerate() {
            let angle = |i: usize| (graph.coords[i] - graph.coords[idx]).to_angle();
            out.sort_by(|a, b| angle(a.end).total_cmp(&angle(b.end)));
        }
        Ok(graph)
    }
    fn faces(
        &self,
        mut visit: impl FnMut(&[Id], &[Point], &[(usize, Edge)]),
    ) -> Vec<(Vec<Point>, Vec<Id>)> {
        let mut seen = HashSet::new();
        let mut result = vec![];
        for (i, out) in self.out.iter().enumerate() {
            for start in out {
                let (mut u, mut e) = (i, *start);
                let mut path = vec![];
                while seen.insert((u, e.end)) {
                    path.push((u, e));
                    let next = &self.out[e.end];
                    let back = next.iter().position(|f| f.end == u).unwrap();
                    u = e.end;
                    e = next[(back + next.len() - 1) % next.len()];
                }
                // Remove dead-end excursions that are traversed in both directions.
                if path.len() < 3 {
                    continue;
                }
                let set: HashSet<_> = path.iter().map(|(i, e)| (*i, e.end)).collect();
                path.retain(|(i, e)| !set.contains(&(e.end, *i)));
                let n = path.len();
                if !(3..=4096).contains(&n) {
                    continue;
                }
                let center: Vec<_> = path.iter().map(|(i, _)| self.coords[*i]).collect();
                if signed_area(&center) < 100. {
                    continue;
                }
                let mut points = vec![];
                let mut boundary = vec![];
                for k in 0..n {
                    let prev = (k + n - 1) % n;
                    let p = center[k];
                    let a = (p - center[prev]).normalize_or_zero();
                    let b = (center[(k + 1) % n] - p).normalize_or_zero();
                    let x = p + a.perp() * path[prev].1.half;
                    let y = p + b.perp() * path[k].1.half;
                    // Collinear runs of different thickness meet at a step.
                    // A midpoint would taper both faces all the way to their
                    // next corners, changing floor spans and usable area.
                    if a.dot(b) > 1. - 1e-10 && x.distance(y) > JOIN {
                        for corner in [x, y] {
                            if points
                                .last()
                                .is_none_or(|q: &Point| q.distance(corner) > JOIN)
                            {
                                points.push(corner);
                            }
                        }
                        boundary.push(path[k].1.id);
                        continue;
                    }
                    let corner = match intersection(x, x + a, y, y + b) {
                        Some((t, _)) if t.abs() < 8. * path[k].1.half.max(path[prev].1.half) => {
                            x + a * t
                        }
                        _ => (x + y) * 0.5,
                    };
                    if points
                        .last()
                        .is_none_or(|q: &Point| q.distance(corner) > JOIN)
                    {
                        points.push(corner)
                    }
                    boundary.push(path[k].1.id);
                }
                boundary.sort_unstable();
                boundary.dedup();
                if signed_area(&points) > 100. && simple_polygon(&points) {
                    visit(&boundary, &points, &path);
                    result.push((points, boundary))
                }
            }
        }
        result
    }
}
pub(crate) struct RoomEdge {
    pub room: Id,
    pub a: Point,
    pub b: Point,
}

impl Level {
    /// The finished floor polygon is inset and may have mitred corners.
    /// Recover its exact centreline runs before extracting part of a plan.
    pub(crate) fn room_spans(&self, rooms: &[Room]) -> Result<BTreeMap<Id, Vec<RoomEdge>>> {
        let mut runs = BTreeMap::<Id, Vec<RoomEdge>>::new();
        let wanted = rooms
            .iter()
            .filter(|r| !r.boundary.is_empty())
            .map(|r| (r.boundary.as_slice(), r))
            .collect::<BTreeMap<_, _>>();
        if wanted.is_empty() {
            return Ok(runs);
        }
        let network = Network::build(&self.walls)?;
        network.faces(|ids, _, path| {
            if let Some(r) = wanted.get(ids) {
                for (u, e) in path {
                    runs.entry(e.id).or_default().push(RoomEdge {
                        room: r.id,
                        a: network.coords[*u],
                        b: network.coords[e.end],
                    })
                }
            }
        });
        Ok(runs)
    }
}
impl Project {
    /// Trace bounded faces, preserving IDs and finishes with the best matching boundary.
    pub fn detect_rooms(&mut self, level: usize) -> Result<()> {
        let l = self.levels.get(level).ok_or("Unknown level")?;
        for wall in &l.walls {
            wall.validate()?
        }
        let mut network = Network::build(&l.walls)?;
        let faces = network.faces(|_, _, _| {});
        network.trim_joints(&mut self.levels[level].walls);
        let old = std::mem::take(&mut self.levels[level].rooms);
        // Trace order depends on the direction of a wall. Reserve unchanged
        // boundaries before assigning split or merged faces. Otherwise a new
        // neighbour traced first can take the name, ID and paint of its parent.
        let mut by_boundary: BTreeMap<Vec<Id>, Vec<usize>> = BTreeMap::new();
        let mut names = HashSet::new();
        for (i, room) in old.iter().enumerate() {
            if !room.boundary.is_empty() {
                by_boundary
                    .entry(room.boundary.clone())
                    .or_default()
                    .push(i);
            }
            names.insert(room.name.clone());
        }
        let mut old: Vec<_> = old.into_iter().map(Some).collect();
        let assigned: Vec<_> = faces
            .iter()
            .map(|(_, ids)| by_boundary.get_mut(ids)?.pop().and_then(|i| old[i].take()))
            .collect();
        let mut rooms = Vec::with_capacity(faces.len());
        let mut number = 1;
        for ((points, boundary), exact) in faces.into_iter().zip(assigned) {
            let mut r = if let Some(r) = exact {
                r
            } else {
                let c = polygon_center(&points);
                let best = old
                    .iter()
                    .enumerate()
                    .filter_map(|(index, candidate)| {
                        let r = candidate.as_ref()?;
                        if r.boundary.is_empty() {
                            return None;
                        }
                        let common = r
                            .boundary
                            .iter()
                            .filter(|id| boundary.binary_search(id).is_ok())
                            .count();
                        let centers =
                            usize::from(r.contains(c)) + usize::from(inside(r.center(), &points));
                        (common + centers >= 2).then_some((index, common * 10 + centers * 5))
                    })
                    .max_by_key(|(_, score)| *score);
                if let Some((i, _)) = best {
                    old[i].take().unwrap()
                } else {
                    let name = loop {
                        let name = format!("Room {number}");
                        number += 1;
                        if names.insert(name.clone()) {
                            break name;
                        }
                    };
                    let mut r = Room::new(self.id(), name, vec![]);
                    r.ceiling = Some(crate::Surface::new([244, 242, 235], crate::Finish::Matte));
                    r
                }
            };
            r.points = points;
            r.boundary = boundary;
            r.keep_boundary_finishes();
            rooms.push(r);
        }
        rooms.extend(old.into_iter().flatten().filter(|r| r.boundary.is_empty()));
        self.levels[level].rooms = rooms;
        Ok(())
    }
    pub fn room_rect(&mut self, level: usize, a: Point, b: Point) -> Result<()> {
        if !crate::valid(a) || !crate::valid(b) || self.levels.get(level).is_none() {
            return Err("Use two corners on an existing floor".into());
        }
        if (b - a).abs().min_element() < 200. {
            return Err("Make the room at least 200 mm across".into());
        }
        let corners = rectangle((a + b) * 0.5, (a - b).abs(), 0.);
        for (x, y) in edges(&corners) {
            // Share even partial runs. Drawing a larger neighbour must not put
            // a second solid wall across an existing doorway.
            let unit = (y - x).normalize();
            let length = x.distance(y);
            let mut covered: Vec<_> = self.levels[level]
                .walls
                .iter()
                .filter(|w| w.arc == 0.)
                .filter(|w| {
                    [w.a, w.b]
                        .into_iter()
                        .all(|p| (p - x).perp_dot(unit).abs() <= JOIN)
                })
                .filter_map(|w| {
                    let u = (w.a - x).dot(unit);
                    let v = (w.b - x).dot(unit);
                    let start = u.min(v).max(0.);
                    let end = u.max(v).min(length);
                    (start < end).then_some((start, end))
                })
                .collect();
            covered.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut cursor = 0.;
            for (start, end) in covered.into_iter().chain([(length, length)]) {
                if start - cursor > JOIN {
                    self.add_wall(level, x + unit * cursor, x + unit * start);
                }
                cursor = cursor.max(end);
            }
        }
        self.detect_rooms(level)
    }
    pub fn move_wall(
        &mut self,
        level: usize,
        id: Id,
        d: Point,
        endpoint: Option<bool>,
    ) -> Result<()> {
        let l = &mut self.levels[level];
        l.editable(id)?;
        let w = l.wall(id).ok_or("Select a wall")?.clone();
        for other in &mut l.walls {
            let delta = |p: Point| {
                if w.moves_joint(p, endpoint) {
                    d
                } else {
                    Point::ZERO
                }
            };
            let (da, db) = (delta(other.a), delta(other.b));
            if other.locked && (da != Point::ZERO || db != Point::ZERO) {
                return Err("A joined wall is locked".into());
            }
            other.a += da;
            other.b += db;
        }
        self.detect_rooms(level)
    }
}
fn intervals(p: &[Point], axis: Point) -> (f64, f64) {
    p.iter()
        .map(|v| v.dot(axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        })
}
pub fn overlap(a: &[Point; 4], b: &[Point; 4]) -> bool {
    [a[1] - a[0], a[3] - a[0], b[1] - b[0], b[3] - b[0]]
        .into_iter()
        .all(|v| {
            let axis = v.normalize_or_zero();
            let x = intervals(a, axis);
            let y = intervals(b, axis);
            x.1 > y.0 + 0.01 && y.1 > x.0 + 0.01
        })
}
/// Most collision tests are local to a single storey. A stair opening and
/// its approach belong to the flight placed on the floor below.
pub fn clearance(l: &Level, level: usize, item: &Item, flights: &[Stairway]) -> Vec<String> {
    let mut warnings = collisions(l, item);
    for stair in flights {
        if let Some(message) = stair.obstruction(level, item) {
            warnings.insert(0, message.to_owned());
            break;
        }
    }
    warnings
}

pub fn collisions(l: &Level, item: &Item) -> Vec<String> {
    if item.walkable() && item.elevation < 65. {
        return vec![];
    }
    let mut warnings = vec![];
    if item.elevation < 65.
        && l.uncovered_voids().iter().any(|region| {
            (inside(item.pos, &region.outer)
                && !region.holes.iter().any(|hole| inside(item.pos, hole)))
                || region.rings().flat_map(edges).any(|(a, b)| {
                    item.intersects_rect(&rectangle(
                        (a + b) * 0.5,
                        pt(a.distance(b), JOIN),
                        (b - a).to_angle(),
                    ))
                })
        })
    {
        warnings.push("Crosses a floor cutout".to_string());
    }
    for other in &l.items {
        if other.id != item.id
            && (item.group.is_none() || item.group != other.group)
            && other.height + other.elevation > item.elevation.max(65.)
            && other.elevation < item.elevation + item.height
            && item.intersects_body(other)
        {
            warnings.push(format!("Overlaps {}", other.name))
        }
    }
    warnings.extend(wall_clearance(l, item, &l.walls));
    warnings
}

/// Check just the modified walls when the furniture stays put.
pub(crate) fn wall_clearance<'a>(
    l: &Level,
    item: &Item,
    walls: impl IntoIterator<Item = &'a Wall>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if item.walkable() && item.elevation < 65. {
        return warnings;
    }
    let empty = ThroughCuts::default();
    let projected = item.mount.is_some().then(|| l.through_cuts());
    for w in walls {
        if w.divider() {
            continue;
        }
        if item.elevation >= w.height.max(w.height_at(w.length())) - 0.01 {
            continue;
        }
        if item.touches_wall(w, projected.as_ref().unwrap_or(&empty))
            && !projected
                .as_ref()
                .is_some_and(|cuts| cuts.cuts_for(item.id).any(|id| id == w.id))
        {
            warnings.push(format!("Touches wall {}", w.id));
        }
        for o in &w.openings {
            if item.elevation >= o.sill + o.height || item.elevation + item.height <= o.sill {
                continue;
            }
            let (x, y) = o.range();
            let (a, b) = (w.point(x), w.point(y));
            let hit = item.occupies(
                &rectangle(
                    (a + b) * 0.5,
                    pt(a.distance(b), w.thickness),
                    (b - a).to_angle(),
                ),
                o.sill,
                o.sill + o.height,
            );
            match o.kind {
                OpeningKind::Door
                    if hit
                        || o.leaves(w).iter().any(|leaf| {
                            item.solids().any(|(pad, b, t)| {
                                b < o.sill + o.height && t > o.sill && leaf.hits(pad)
                            })
                        }) =>
                {
                    warnings.push(format!("Blocks door {}", o.id))
                }
                OpeningKind::Passage if hit => warnings.push(format!("Blocks passage {}", o.id)),
                OpeningKind::Window if hit => warnings.push(format!("Touches window {}", o.id)),
                _ => (),
            }
        }
    }
    warnings
}
pub fn can_walk(l: &Level, p: Point, radius: f64) -> bool {
    l.through_cuts().can_walk(l, p, radius)
}
pub fn walk(l: &Level, p: Point, delta: Point) -> Point {
    l.through_cuts().walk(l, p, delta)
}

pub(crate) const DOOR_CLEARANCE: f64 = 60.;
pub(crate) const OVERHEAD_CLEARANCE: f64 = 110.;

/// A visitor borrows the same wall and slab cuts as the view. Height is a
/// navigation preference and never changes the building or its access audits.
#[derive(Clone, Copy)]
pub struct Visitor<'a> {
    cuts: &'a ThroughCuts,
    pub(crate) overhead: f64,
    doorway: f64,
}

impl<'a> From<&'a ThroughCuts> for Visitor<'a> {
    fn from(cuts: &'a ThroughCuts) -> Self {
        cuts.visitor(crate::scene::VISITOR_HEIGHT)
    }
}

impl ThroughCuts {
    pub fn visitor(&self, height_mm: f64) -> Visitor<'_> {
        // Preserve the usual 1.80 m lintel and 1.85 m overhead clearances
        // for the default 1.74 m visitor. Allow extra room below furnishings.
        let height = height_mm.clamp(
            crate::scene::MIN_VISITOR_HEIGHT,
            crate::scene::MAX_VISITOR_HEIGHT,
        );
        Visitor {
            cuts: self,
            overhead: height + OVERHEAD_CLEARANCE,
            doorway: height + DOOR_CLEARANCE,
        }
    }
    pub fn can_walk(&self, l: &Level, p: Point, radius: f64) -> bool {
        Visitor::from(self).can_walk(l, p, radius)
    }
    pub fn walk(&self, l: &Level, p: Point, delta: Point) -> Point {
        Visitor::from(self).walk(l, p, delta)
    }
}

impl Visitor<'_> {
    pub fn can_walk(&self, l: &Level, p: Point, radius: f64) -> bool {
        self.can_walk_route(l, p, radius, &[], (0, false, 0.))
    }
    pub(crate) fn can_walk_route(
        &self,
        l: &Level,
        p: Point,
        radius: f64,
        paths: &[Stairway],
        (level, on_route, feet): (usize, bool, f64),
    ) -> bool {
        let flight = |id| {
            paths
                .iter()
                .find(|s| s.item == id && s.measured() && s.connects(level))
        };
        !self.cuts.over_void(l, p, radius)
            && !self
                .cuts
                .over_shaft_except(l, p, radius, |id| on_route && flight(id).is_some())
            && (l.layers[0].hidden
                || !l.walls.iter().any(|w| {
                    // A wall that supports the next tread can extend one
                    // riser above the current foot position.
                    !w.hidden
                        && !(on_route && feet > 0. && w.height.max(w.end_height) < feet + 200.)
                        && w.may_reach(p, radius)
                        && w.pads_below(self.cuts, self.doorway)
                            .any(|pad| pad.blocks(p, radius))
                }))
            && (l.layers[1].hidden
                || !l.items.iter().any(|i| {
                    if i.hidden {
                        return false;
                    }
                    if i.shaft.is_some()
                        && let Some(s) = flight(i.id)
                    {
                        if s.lower == level && s.has_clearance(self.overhead) {
                            return !on_route && s.blocked_below(p, radius, self.overhead);
                        }
                        return !on_route
                            && (inside(p, &s.outline)
                                || edges(&s.outline)
                                    .any(|(a, b)| segment_projection(p, a, b).1 < radius));
                    }
                    i.blocks_at(p, radius, feet, self.overhead)
                }))
            && !self
                .cuts
                .spanning_below(l.id, self.doorway)
                .any(|pad| pad.blocks(p, radius))
    }
    pub fn walk(&self, l: &Level, mut p: Point, delta: Point) -> Point {
        let steps = (delta.length() / 60.).ceil().clamp(1., 200.) as usize;
        let d = delta / steps as f64;
        for _ in 0..steps {
            for part in [pt(d.x, 0.), pt(0., d.y)] {
                if self.can_walk(l, p + part, 160.) {
                    p += part
                }
            }
        }
        p
    }
}
pub fn walk_start(l: &Level) -> Point {
    walk_start_in(l, (&l.through_cuts()).into())
}
fn walk_start_in(l: &Level, visitor: Visitor<'_>) -> Point {
    for r in l.rooms.iter().filter(|r| !r.hidden && !r.floor_hidden) {
        let c = r.center();
        if r.contains(c) && visitor.can_walk(l, c, 200.) {
            return c;
        }
        if let Some((a, b)) = bounds(r.points.iter().copied()) {
            for i in 1..10 {
                for j in 1..10 {
                    let p = a + (b - a) * pt(i as f64 / 10., j as f64 / 10.);
                    if r.contains(p) && visitor.can_walk(l, p, 180.) {
                        return p;
                    }
                }
            }
        }
    }
    let (a, b) = l.bounds();
    let c = (a + b) * 0.5;
    if visitor.can_walk(l, c, 160.) {
        c
    } else {
        a - Point::splat(500.)
    }
}

pub fn earcutr_poly(flat: &[f64]) -> Result<Vec<u32>> {
    earcutr::earcut(flat, &[], 2)
        .map(|v| v.into_iter().map(|i| i as u32).collect())
        .map_err(|e| e.to_string())
}

/// Begin inside a clear external doorway and look into its room. When the
/// project only has internal doors, face the nearest one from a free point.
pub fn visit_start(l: &Level) -> (Point, f32) {
    visit_start_in(l, &l.through_cuts())
}
pub fn visit_start_in<'a>(l: &Level, visitor: impl Into<Visitor<'a>>) -> (Point, f32) {
    let visitor = visitor.into();
    let heading = |d: Point| d.x.atan2(-d.y) as f32;
    let mut entry: Option<(f64, Point, f32)> = None;
    let mut internal = vec![];
    if !l.layers[0].hidden && l.walls.iter().any(|w| !w.openings.is_empty()) {
        let runs = l.wall_runs();
        for w in &l.walls {
            if w.hidden || w.openings.is_empty() {
                continue;
            }
            for o in w
                .openings
                .iter()
                .filter(|o| !o.hidden && o.walkable_at(visitor.doorway) && o.width >= 375.)
            {
                let mut touching = runs
                    .get(&w.id)
                    .into_iter()
                    .flatten()
                    .filter(|r| r.from <= o.offset && o.offset < r.to)
                    .filter_map(|r| l.room(r.room?));
                let Some(room) = touching.next() else {
                    continue;
                };
                let middle = w.point(o.offset);
                if touching.next().is_some() {
                    internal.push(middle);
                    continue;
                }
                let normal = (w.point(o.offset + 1.) - w.point(o.offset - 1.))
                    .normalize_or_zero()
                    .perp();
                let score = room.area();
                if entry.is_some_and(|(best, _, _)| best >= score) {
                    continue;
                }
                'side: for axis in [normal, -normal] {
                    for depth in [1050., 720., 430., 215.] {
                        let p = middle + axis * (depth + w.thickness / 2.);
                        if !room.contains(p) || !visitor.can_walk(l, p, 195.) {
                            continue;
                        }
                        let dir = axis * 0.52 + (room.center() - p).normalize_or_zero() * 0.48;
                        entry = Some((score, p, heading(dir)));
                        break 'side;
                    }
                }
            }
        }
    }
    if let Some((_, pos, yaw)) = entry {
        return (pos, yaw);
    }
    let start = walk_start_in(l, visitor);
    let dir = internal
        .into_iter()
        .min_by(|a, b| {
            a.distance_squared(start)
                .total_cmp(&b.distance_squared(start))
        })
        .map_or(-Point::Y, |target| target - start);
    (start, heading(dir))
}

//! A staircase links floors only when it ends at a landing and fits entirely
//! inside both room outlines. Moving the stairs recomputes both slab cutouts.
use crate::*;
mod audit;
pub use audit::{StairAccess, WalkStop};
mod measured;
mod path;
mod scan;
mod spiral;
use spiral::Spiral;
mod step;
pub(crate) use path::Path as StairPath;
use step::Landing;

#[derive(Clone, Debug)]
pub struct Stairway {
    pub item: Id,
    pub lower: usize,
    pub upper: usize,
    pub bottom_room: Id,
    pub top_room: Id,
    pub corners: [Point; 4],
    center: Point,
    angle: f64,
    path: StairPath,
    parts: Vec<[Point; 4]>,
    underside: Vec<(crate::footprint::Pad, f64)>,
    pub outline: Vec<Point>,
    pub(crate) route: Vec<[f64; 3]>,
}
impl Stairway {
    fn local(&self, p: Point) -> Point {
        rotate(p - self.center, -self.angle)
    }
    fn world(&self, p: Point) -> Point {
        self.center + rotate(p, self.angle)
    }
    fn progress(&self, p: Point) -> f64 {
        if self.measured() {
            return self.trace().progress((self.local(p) * 0.001).to_array());
        }
        self.path
            .profile
            .progress((self.local(p) * 0.001).to_array())
    }
    pub fn contains(&self, p: Point) -> bool {
        self.progress(p) >= 0.
    }
    pub fn overlaps(&self, shape: &[Point; 4]) -> bool {
        self.parts.iter().any(|r| overlap(shape, r))
    }
    pub(crate) fn viewer_profile(&self) -> (i32, f64, f64) {
        let s = self.path.profile;
        (
            s.turn,
            s.width,
            if self.measured() {
                self.route.len() as f64
            } else {
                s.rest
            },
        )
    }
    /// A valid arrival point should be on a landing, away from the floor opening.
    pub fn entrance(l: &Level, level: usize, links: &[Self]) -> (Point, f32) {
        Self::entrance_in(l, level, links, &l.through_cuts())
    }
    pub fn entrance_in<'a>(
        l: &Level,
        level: usize,
        links: &[Self],
        visitor: impl Into<Visitor<'a>>,
    ) -> (Point, f32) {
        let visitor = visitor.into();
        let start = visit_start_in(l, visitor);
        let Some(flight) = links
            .iter()
            .find(|f| f.connects(level) && f.contains(start.0))
        else {
            return start;
        };
        let (door, dir) = flight.end(level);
        for space in [650., 350., 175.] {
            let at = door - dir * space;
            if l.rooms.iter().any(|r| r.contains(at))
                && visitor.can_walk(l, at, 160.)
                && !links.iter().any(|f| f.connects(level) && f.contains(at))
            {
                let d = door - at;
                return (at, d.x.atan2(-d.y) as f32);
            }
        }
        start
    }
    pub fn connects(&self, level: usize) -> bool {
        self.lower == level || self.upper == level
    }
    /// Plan symbols, landing guards and the flight share the item's local frame.
    pub fn treads(&self) -> impl Iterator<Item = [Point; 2]> + '_ {
        let spiral = self.path.spiral();
        self.path.runs.iter().flat_map(move |run| {
            let side = run.side() * self.path.width * 0.5;
            let first = usize::from(run.first == 0);
            let stop = run.count
                + usize::from(
                    spiral.is_none() && !self.measured() && run.first + run.count < self.path.steps,
                );
            (first..stop).map(move |k| {
                if let Some(s) = spiral {
                    let t = run.first as f64 / self.path.steps as f64;
                    return [self.world(s.at(t, 0.)), self.world(s.at(t, 1.))];
                }
                let p = run.start.lerp(run.end, k as f64 / run.count as f64);
                [self.world(p - side), self.world(p + side)]
            })
        })
    }

    /// The line follows the centre of both flights and their flat landing.
    /// The plan of the upper storey points back the other way.
    pub fn arrow(&self, level: usize) -> Vec<[Point; 2]> {
        let first = self.path.runs[0];
        let last = *self.path.runs.last().unwrap();
        let mut points = if let Some(s) = self.path.spiral() {
            (0..=32)
                .map(|k| s.at(0.08 + 0.84 * k as f64 / 32., 0.5))
                .collect()
        } else {
            vec![first.start.lerp(first.end, 0.14)]
        };
        if self.measured() {
            points.extend(self.path.runs.iter().skip(1).map(|r| r.start));
        }
        if self.path.landing.is_some() {
            points.push(first.end + first.dir() * self.path.width * 0.5);
            if self.path.profile.turn.abs() == 2 {
                points.push(last.start - last.dir() * self.path.width * 0.5);
            }
        }
        if self.path.spiral().is_none() {
            points.push(last.end.lerp(last.start, 0.14));
        }
        if level == self.upper {
            points.reverse();
        }
        let mut lines: Vec<_> = points
            .windows(2)
            .map(|p| [self.world(p[0]), self.world(p[1])])
            .collect();
        let [a, tip] = *lines.last().unwrap();
        let dir = (tip - a).normalize_or_zero();
        let size = (self.path.width * 0.24).min(
            tip.distance(a)
                * if self.path.spiral().is_some() {
                    2.
                } else {
                    0.21
                },
        );
        let base = tip - dir * size;
        let wing = dir.perp() * size * 0.72;
        lines.extend([[tip, base + wing], [tip, base - wing]]);
        lines
    }
    /// Room for an UP/DN badge depends on the usable run, including the
    /// bend. The subdivision of an arc into short chords is immaterial.
    pub fn arrow_label(&self, level: usize) -> (Point, f64) {
        if self.measured() {
            let at = if level == self.upper { 0.72 } else { 0.28 };
            let idx = (at * self.path.steps as f64) as usize;
            return (
                self.world(self.path.runs[idx].start),
                self.path
                    .runs
                    .iter()
                    .map(|r| r.start.distance(r.end))
                    .sum::<f64>()
                    * 0.4,
            );
        }
        if let Some(s) = self.path.spiral() {
            let at = if level == self.upper { 0.76 } else { 0.24 };
            let length = self
                .path
                .runs
                .iter()
                .map(|r| r.start.distance(r.end))
                .sum::<f64>();
            (self.world(s.at(at, 0.5)), length * 0.4)
        } else {
            let [from, to] = self.arrow(level)[0];
            (from.lerp(to, 0.32), from.distance(to))
        }
    }
    fn end(&self, level: usize) -> (Point, Point) {
        if let Some(spiral) = self.path.spiral() {
            let (at, dir) = if level == self.upper {
                (spiral.at(1., 0.5), -spiral.exit())
            } else {
                (spiral.at(0., 0.5), -spiral.approach())
            };
            return (self.world(at), rotate(dir, self.angle));
        }
        if level == self.upper {
            let last = *self.path.runs.last().unwrap();
            (self.world(last.end), rotate(-last.dir(), self.angle))
        } else {
            let first = self.path.runs[0];
            (self.world(first.start), rotate(first.dir(), self.angle))
        }
    }
    pub fn opening_area(&self) -> f64 {
        signed_area(&self.path.outline).abs() / 1e6
    }
    pub(crate) fn landing(&self, level: usize) -> Point {
        let (door, dir) = self.end(level);
        door - dir * 360.
    }
    pub(crate) fn blocks_path(&self, at: Point, radius: f64) -> bool {
        self.contains(at)
            || edges(&self.outline).any(|(a, b)| segment_projection(at, a, b).1 < radius)
    }
    pub(crate) fn has_underpass(&self) -> bool {
        self.has_clearance(1850.)
    }
    pub(crate) fn has_clearance(&self, overhead: f64) -> bool {
        self.underside.iter().any(|&(_, base)| base >= overhead)
    }
    pub(crate) fn low_parts(&self) -> impl Iterator<Item = crate::footprint::Pad> + '_ {
        self.parts_below(1850.)
    }
    fn parts_below(&self, overhead: f64) -> impl Iterator<Item = crate::footprint::Pad> + '_ {
        self.underside
            .iter()
            .filter(move |(_, base)| *base < overhead)
            .map(|&(p, _)| p)
    }
    pub(crate) fn blocked_below(&self, at: Point, radius: f64, overhead: f64) -> bool {
        self.parts_below(overhead).any(|p| p.blocks(at, radius))
    }
    pub fn obstruction(&self, level: usize, item: &Item) -> Option<&'static str> {
        if !self.connects(level) || self.item == item.id || item.elevation >= 2000. {
            return None;
        }
        if self.parts.iter().any(|rect| item.intersects_rect(rect))
            && (level == self.upper
                || self.underside.is_empty()
                || self.underside.iter().any(|(p, under)| {
                    item.elevation + item.height > *under + 0.01
                        && item.pads().any(|a| p.intersects(a))
                }))
        {
            return Some(if level == self.upper {
                "Overlaps the stair opening"
            } else {
                "Overlaps the stairs"
            });
        }
        let zone = rectangle(
            self.landing(level),
            pt(self.path.width, 720.),
            self.end(level).1.perp().to_angle(),
        );
        if !item.walkable() && item.occupies(&zone, 65., 1850.) {
            return Some("Blocks the stair landing");
        }
        None
    }
    pub fn height(&self, p: &Project, at: Point) -> f64 {
        let low = p.levels[self.lower].elevation;
        low + (p.levels[self.upper].elevation - low) * self.progress(at).clamp(0., 1.)
    }
}
fn enclosing_room(level: &Level, parts: &[[Point; 4]]) -> Option<Id> {
    level
        .rooms
        .iter()
        .find(|room| {
            // A concave outline can enter and leave through the same edge even
            // when all four corners are inside the room.
            !room.floor_hidden
                && parts.iter().all(|footprint| {
                    footprint.iter().all(|&point| room.contains(point))
                        && !room.edges().any(|(a, b)| {
                            overlap(
                                footprint,
                                &rectangle(
                                    (a + b) * 0.5,
                                    pt(a.distance(b), JOIN),
                                    (b - a).to_angle(),
                                ),
                            )
                        })
                })
        })
        .map(|r| r.id)
}
impl Project {
    pub fn stairways(&self) -> Vec<Stairway> {
        self.for_display().stair_links(true)
    }
    /// Costing and placement include the physical openings even with their
    /// drawing layers temporarily hidden.
    pub(crate) fn stair_links(&self, visible_only: bool) -> Vec<Stairway> {
        if self.levels.len() < 2 {
            return vec![];
        }
        let mut result = self.measured_stairs(visible_only);
        for (lower, l) in self.levels.iter().enumerate() {
            if visible_only && (l.layers[0].hidden || l.layers[1].hidden) {
                continue;
            }
            let Some((upper, landing)) = self
                .levels
                .iter()
                .enumerate()
                .filter(|(_, u)| u.elevation > l.elevation + 100.)
                .min_by(|(_, a), (_, b)| a.elevation.total_cmp(&b.elevation))
            else {
                continue;
            };
            if visible_only && landing.layers[0].hidden {
                continue;
            }
            for stair in l.items.iter().filter(|i| {
                i.kind == "stairs"
                    && i.shaft.is_none()
                    && i.elevation <= 35.
                    && i.width >= 400.
                    && i.depth >= 500.
            }) {
                if (l.elevation + stair.elevation + stair.height - landing.elevation).abs() > 100. {
                    continue;
                }
                let path = StairPath::new(stair);
                if path.width < 400.
                    || (path.spiral().is_none()
                        && path.runs.iter().any(|r| r.start.distance(r.end) < 250.))
                {
                    continue;
                }
                let angle = stair.angle.to_radians();
                let parts = path.rectangles(stair.pos, angle);
                let outline = path
                    .outline
                    .iter()
                    .map(|&v| stair.pos + rotate(v, angle))
                    .collect();
                let corners = stair.points();
                let Some(bottom_room) = enclosing_room(l, &parts) else {
                    continue;
                };
                let Some(top_room) = enclosing_room(landing, &parts) else {
                    continue;
                };
                if result.iter().any(|other| {
                    (other.connects(lower) || other.connects(upper))
                        && parts.iter().any(|part| other.overlaps(part))
                }) {
                    continue;
                }
                result.push(Stairway {
                    item: stair.id,
                    lower,
                    upper,
                    bottom_room,
                    top_room,
                    corners,
                    center: stair.pos,
                    angle,
                    path,
                    underside: stair.underside(),
                    parts,
                    outline,
                    route: vec![],
                });
            }
        }
        result
    }
    /// Validate a direct placement from the plan at the same height as a
    /// walking visitor. A drag can cross walls, but cannot end inside one.
    pub fn visitor_landing(
        &self,
        links: &[Stairway],
        level: usize,
        pos: Point,
        visitor: Visitor<'_>,
    ) -> Option<f64> {
        let floor = self.levels.get(level)?;
        // A plan drop has no approach direction. Prefer a tread on the
        // active storey's half of the flight. Its far half may instead be
        // an opening above the flight, or a low beam over the lower floor.
        let mut blocked = false;
        let mut tread = None;
        for flight in links
            .iter()
            .filter(|s| s.connects(level) && s.contains(pos))
        {
            let upstairs = level == flight.upper;
            if (flight.progress(pos) >= 0.5) == upstairs {
                let at = (flight.local(pos) * 0.001).to_array();
                if !matches!(
                    flight.gate(at, at, upstairs, visitor.overhead),
                    Landing::Blocked
                ) {
                    tread = Some(flight);
                    break;
                }
                blocked = true;
            } else if upstairs
                || !flight.has_clearance(visitor.overhead)
                || flight.blocked_below(pos, 160., visitor.overhead)
            {
                blocked = true;
            }
        }
        if blocked && tread.is_none() {
            return None;
        }
        let height = tread.map_or(floor.elevation, |s| s.height(self, pos));
        let traced = tread.is_some_and(Stairway::measured);
        visitor
            .can_walk_route(
                floor,
                pos,
                160.,
                links,
                (level, traced, height - floor.elevation),
            )
            .then_some(height)
    }

    /// Walk from a landing, along a flight or across a level. The plan follows
    /// the nearest storey and camera height is continuous between storeys.
    pub fn walk_levels(
        &self,
        links: &[Stairway],
        level: usize,
        pos: Point,
        delta: Point,
    ) -> (usize, Point, f64) {
        self.walk_levels_in(links, level, pos, delta, &self.walking_cuts())
    }
    fn walking_cuts(&self) -> ThroughCuts {
        let mut cuts = ThroughCuts::default();
        for l in &self.levels {
            cuts.append(self.through_cuts(l));
        }
        cuts
    }
    pub fn walk_levels_in(
        &self,
        links: &[Stairway],
        level: usize,
        pos: Point,
        delta: Point,
        cuts: &ThroughCuts,
    ) -> (usize, Point, f64) {
        self.walk_at_height(links, (level, pos, None), delta, cuts)
    }

    /// The reference elevation keeps a visitor on the same flight when
    /// staircases share the same well on adjacent floors.
    pub fn walk_at_height<'a>(
        &self,
        links: &[Stairway],
        (mut level, mut pos, height): (usize, Point, Option<f64>),
        delta: Point,
        visitor: impl Into<Visitor<'a>>,
    ) -> (usize, Point, f64) {
        let visitor = visitor.into();
        let distance = |s: &Stairway| match height {
            Some(y) => (s.height(self, pos) - y).abs(),
            None => s.trace().distance2((s.local(pos) * 0.001).to_array()),
        };
        let mut active = links
            .iter()
            .filter(|s| {
                s.measured()
                    && s.connects(level)
                    && s.contains(pos)
                    && (s.progress(pos) >= 0.5) == (s.upper == level)
            })
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let steps = (delta.length() / 45.).ceil().clamp(1., 300.) as usize;
        let step = delta / steps as f64;
        for _ in 0..steps {
            for d in [pt(step.x, 0.), pt(0., step.y)] {
                if d == Point::ZERO {
                    continue;
                }
                let to = pos + d;
                let mut dest = level;
                let mut clear = true;
                let mut traced = false;
                let mut feet = 0.;
                let mut following = None;
                for link in links
                    .iter()
                    .filter(|s| s.connects(level) && active.is_none_or(|a| s.item == a.item))
                {
                    let start = (link.local(pos) * 0.001).to_array();
                    let end = (link.local(to) * 0.001).to_array();
                    // When two measured flights share a well, the current
                    // storey distinguishes the lower and upper half-turns.
                    if link.measured() {
                        let t = link.trace().progress(start);
                        if t >= 0. && (t >= 0.5) != (level == link.upper) {
                            continue;
                        }
                    }
                    match link.gate(start, end, level == link.upper, visitor.overhead) {
                        Landing::Outside => continue,
                        Landing::Beneath => {
                            if link.blocked_below(to, 160., visitor.overhead) {
                                clear = false;
                                break;
                            }
                            continue;
                        }
                        Landing::Blocked => {
                            clear = false;
                            if link.measured() {
                                continue;
                            }
                            break;
                        }
                        Landing::Lower => dest = link.lower,
                        Landing::Upper => dest = link.upper,
                    }
                    clear = true;
                    traced = link.measured();
                    if link.contains(to) {
                        feet = link.height(self, to) - self.levels[dest].elevation;
                        if traced {
                            following = Some(link);
                        }
                    }
                    break;
                }
                if clear
                    && visitor.can_walk_route(
                        &self.levels[dest],
                        to,
                        160.,
                        links,
                        (dest, traced, feet),
                    )
                {
                    pos = to;
                    active = following;
                    level = dest
                }
            }
        }
        let elevation = active
            .into_iter()
            .chain(links.iter())
            .find(|s| {
                s.connects(level)
                    && s.contains(pos)
                    && (!(s.measured() || s.has_clearance(visitor.overhead))
                        || (s.progress(pos) >= 0.5) == (level == s.upper))
            })
            .map_or(self.levels[level].elevation, |stair| {
                stair.height(self, pos)
            });
        (level, pos, elevation)
    }
}

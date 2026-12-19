//! A staircase links floors only when it ends at a landing and fits entirely
//! inside both room outlines. Moving the stairs recomputes both slab cutouts.
use crate::*;
mod path;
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
    pub outline: Vec<Point>,
}
impl Stairway {
    fn local(&self, p: Point) -> Point {
        rotate(p - self.center, -self.angle)
    }
    fn world(&self, p: Point) -> Point {
        self.center + rotate(p, self.angle)
    }
    fn progress(&self, p: Point) -> f64 {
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
        (s.turn, s.width, s.rest)
    }
    /// A valid arrival point should be on a landing, away from the floor opening.
    pub fn entrance(l: &Level, level: usize, links: &[Self]) -> (Point, f32) {
        Self::entrance_in(l, level, links, &l.through_cuts())
    }
    pub fn entrance_in(
        l: &Level,
        level: usize,
        links: &[Self],
        cuts: &ThroughCuts,
    ) -> (Point, f32) {
        let start = visit_start_in(l, cuts);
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
                && cuts.can_walk(l, at, 160.)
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
                + usize::from(spiral.is_none() && run.first + run.count < self.path.steps);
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
    pub fn obstruction(&self, level: usize, item: &Item) -> Option<&'static str> {
        if !self.connects(level) || self.item == item.id || item.elevation >= 2000. {
            return None;
        }
        if self.parts.iter().any(|rect| item.intersects_rect(rect)) {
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
        if !item.walkable() && item.intersects_rect(&zone) {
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
        self.stair_links(true)
    }
    /// Costing and placement include the physical openings even with their
    /// drawing layers temporarily hidden.
    pub(crate) fn stair_links(&self, visible_only: bool) -> Vec<Stairway> {
        if self.levels.len() < 2 {
            return vec![];
        }
        let mut result: Vec<Stairway> = vec![];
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
                    parts,
                    outline,
                });
            }
        }
        result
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
        let mut cuts = ThroughCuts::default();
        for l in &self.levels {
            cuts.append(self.through_cuts(l));
        }
        self.walk_levels_in(links, level, pos, delta, &cuts)
    }
    pub fn walk_levels_in(
        &self,
        links: &[Stairway],
        mut level: usize,
        mut pos: Point,
        delta: Point,
        cuts: &ThroughCuts,
    ) -> (usize, Point, f64) {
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
                for link in links.iter().filter(|s| s.connects(level)) {
                    let start = (link.local(pos) * 0.001).to_array();
                    let end = (link.local(to) * 0.001).to_array();
                    match link.path.profile.landing(start, end, level == link.upper) {
                        Landing::Outside => continue,
                        Landing::Blocked => clear = false,
                        Landing::Lower => dest = link.lower,
                        Landing::Upper => dest = link.upper,
                    }
                    break;
                }
                if clear && cuts.can_walk(&self.levels[dest], to, 160.) {
                    pos = to;
                    level = dest
                }
            }
        }
        let elevation = links
            .iter()
            .find(|s| s.connects(level) && s.contains(pos))
            .map_or(self.levels[level].elevation, |stair| {
                stair.height(self, pos)
            });
        (level, pos, elevation)
    }
}

//! A staircase links floors only when it ends at a landing and fits entirely
//! inside both room outlines. Moving the stairs recomputes both slab cutouts.
use crate::*;
mod step;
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
    width: f64,
    depth: f64,
    steps: usize,
}
impl Stairway {
    fn local(&self, p: Point) -> Point {
        rotate(p - self.center, -self.angle)
    }
    fn progress(&self, p: Point) -> f64 {
        (0.5 - self.local(p).y / self.depth).clamp(0., 1.)
    }
    pub fn contains(&self, p: Point) -> bool {
        let d = self.local(p).abs();
        d.x <= self.width / 2. && d.y <= self.depth / 2.
    }
    /// A valid arrival point should be on a landing, away from the floor opening.
    pub fn entrance(l: &Level, level: usize, links: &[Self]) -> (Point, f32) {
        let start = visit_start(l);
        let Some(flight) = links
            .iter()
            .find(|f| f.connects(level) && f.contains(start.0))
        else {
            return start;
        };
        let sign = if flight.lower == level { 1. } else { -1. };
        for space in [650., 350., 175.] {
            let at =
                flight.center + rotate(pt(0., sign * (flight.depth / 2. + space)), flight.angle);
            if l.rooms.iter().any(|r| inside(at, &r.points))
                && can_walk(l, at, 160.)
                && !links.iter().any(|f| f.connects(level) && f.contains(at))
            {
                let d = flight.center - at;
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
        let [a, b, c, d] = self.corners;
        (1..self.steps).map(move |step| {
            let t = step as f64 / self.steps as f64;
            [a.lerp(d, t), b.lerp(c, t)]
        })
    }

    /// The arrow points towards the other floor. Its direction is reversed
    /// on the upstairs plan, even when a flight has been rotated.
    pub fn arrow(&self, level: usize) -> [[Point; 2]; 3] {
        let dir = self.direction(level);
        let half = dir * (self.depth * 0.36);
        let tip = self.center + half;
        let size = (self.width * 0.24).min(self.depth * 0.15);
        let base = tip - dir * size;
        let wing = dir.perp() * size * 0.72;
        [
            [self.center - half, tip],
            [tip, base + wing],
            [tip, base - wing],
        ]
    }
    fn direction(&self, level: usize) -> Point {
        let up = rotate(-Point::Y, self.angle);
        if level == self.upper { -up } else { up }
    }
    pub fn opening_area(&self) -> f64 {
        self.width * self.depth / 1e6
    }
    pub(crate) fn landing(&self, level: usize) -> Point {
        self.center - self.direction(level) * (self.depth * 0.5 + 360.)
    }
    pub(crate) fn blocks_path(&self, at: Point, radius: f64) -> bool {
        let d = self.local(at).abs();
        d.x < self.width / 2. + radius && d.y < self.depth / 2. + radius
    }
    pub fn obstruction(&self, level: usize, item: &Item) -> Option<&'static str> {
        if !self.connects(level) || self.item == item.id || item.elevation >= 2000. {
            return None;
        }
        let shape = item.points();
        if overlap(&shape, &self.corners) {
            return Some(if level == self.upper {
                "Overlaps the stair opening"
            } else {
                "Overlaps the stairs"
            });
        }
        let zone = rectangle(self.landing(level), pt(self.width, 720.), self.angle);
        if !item.walkable() && overlap(&shape, &zone) {
            return Some("Blocks the stair landing");
        }
        None
    }
    pub fn height(&self, p: &Project, at: Point) -> f64 {
        let low = p.levels[self.lower].elevation;
        low + (p.levels[self.upper].elevation - low) * self.progress(at)
    }
}
fn enclosing_room(level: &Level, footprint: &[Point; 4]) -> Option<Id> {
    level
        .rooms
        .iter()
        .find(|room| {
            // A concave outline can enter and leave through the same edge even
            // when all four corners are inside the room.
            footprint.iter().all(|&point| inside(point, &room.points))
                && !edges(&room.points).any(|(a, b)| {
                    overlap(
                        footprint,
                        &rectangle((a + b) * 0.5, pt(a.distance(b), JOIN), (b - a).to_angle()),
                    )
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
                i.kind == "stairs" && i.elevation <= 35. && i.width >= 400. && i.depth >= 500.
            }) {
                if (l.elevation + stair.elevation + stair.height - landing.elevation).abs() > 100. {
                    continue;
                }
                let corners = stair.points();
                let Some(bottom_room) = enclosing_room(l, &corners) else {
                    continue;
                };
                let Some(top_room) = enclosing_room(landing, &corners) else {
                    continue;
                };
                if result.iter().any(|other| {
                    (other.connects(lower) || other.connects(upper))
                        && overlap(&corners, &other.corners)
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
                    angle: stair.angle.to_radians(),
                    width: stair.width,
                    depth: stair.depth,
                    steps: (stair.height / 180.).round().clamp(3., 32.) as usize,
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
        mut level: usize,
        mut pos: Point,
        delta: Point,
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
                    match step::landing(
                        start,
                        end,
                        link.width / 2000.,
                        link.depth / 2000.,
                        level == link.upper,
                    ) {
                        Landing::Outside => continue,
                        Landing::Blocked => clear = false,
                        Landing::Lower => dest = link.lower,
                        Landing::Upper => dest = link.upper,
                    }
                    break;
                }
                if clear && can_walk(&self.levels[dest], to, 160.) {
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

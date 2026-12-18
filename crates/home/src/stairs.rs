//! A staircase links floors only when it ends at a landing and fits entirely
//! inside both room outlines. Moving the stairs recomputes both slab cutouts.
use crate::*;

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
}
impl Stairway {
    fn local(&self, p: Point) -> Point {
        rotate(p - self.center, -self.angle)
    }
    fn progress(&self, p: Point) -> f64 {
        (0.5 - self.local(p).y / self.depth).clamp(0., 1.)
    }
    fn contains(&self, p: Point) -> bool {
        let d = self.local(p).abs();
        d.x <= self.width / 2. && d.y <= self.depth / 2.
    }
    pub fn connects(&self, level: usize) -> bool {
        self.lower == level || self.upper == level
    }
    pub fn height(&self, p: &Project, at: Point) -> f64 {
        let low = p.levels[self.lower].elevation;
        low + (p.levels[self.upper].elevation - low) * self.progress(at)
    }
}
fn enclosing_room(level: &Level, footprint: &[Point; 4]) -> Option<Id> {
    if level.layers[0].hidden {
        return None;
    }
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
        let mut result: Vec<Stairway> = vec![];
        for (lower, l) in self.levels.iter().enumerate() {
            if l.layers[1].hidden {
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
                    let before = link.contains(pos);
                    let after = link.contains(to);
                    if !before && !after {
                        continue;
                    }
                    if after {
                        let t = link.progress(to);
                        let allowed = if level == link.lower {
                            t < 0.13
                        } else {
                            t > 0.87
                        };
                        clear =
                            (before || allowed) && link.local(to).x.abs() <= link.width / 2. - 150.;
                        dest = if t < 0.5 { link.lower } else { link.upper };
                    } else {
                        clear = link.local(to).y.abs() >= link.depth / 2.;
                        dest = if link.local(to).y > 0. {
                            link.lower
                        } else {
                            link.upper
                        };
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

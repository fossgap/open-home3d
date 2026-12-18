//! Candidate checks for circulation. The plan stays freely editable. These
//! constraints apply only while choosing a spot for a suggested furnishing.
use super::*;

fn seat(i: &Item) -> bool {
    matches!(i.kind.as_str(), "sofa" | "chair" | "bench")
}

fn front(i: &Item, other: &Item) -> Option<[Point; 4]> {
    let (width, depth) = match i.kind.as_str() {
        "sofa" | "chair" | "bench" => match other.kind.as_str() {
            "coffee" => (i.width * 0.8, 320.),
            "lamp" | "plant" | "pot" => (i.width * 0.9, 620.),
            _ => (i.width * 0.75, 390.),
        },
        "wardrobe" | "fridge" | "washer" => (i.width * 0.86, 530.),
        "stove" | "sink" | "basin" => (i.width * 0.8, 450.),
        _ => return None,
    };
    let angle = i.angle.to_radians();
    Some(rectangle(
        i.pos + rotate(pt(0., (i.depth + depth) * 0.5), angle),
        pt(width, depth),
        angle,
    ))
}

pub(super) fn usable(l: &Level, room: &Room, candidate: &Item) -> bool {
    if candidate.walkable() {
        return true;
    }
    if seat(candidate)
        && !inside(
            candidate.pos
                + rotate(
                    pt(0., candidate.depth * 0.5 + 380.),
                    candidate.angle.to_radians(),
                ),
            &room.points,
        )
    {
        return false;
    }
    l.items
        .iter()
        .filter(|i| i.id != candidate.id && !i.walkable())
        .all(|i| compatible(i, candidate))
}

pub(super) fn compatible(i: &Item, candidate: &Item) -> bool {
    !front(i, candidate).is_some_and(|zone| overlap(&candidate.points(), &zone))
        && !front(candidate, i).is_some_and(|zone| overlap(&i.points(), &zone))
}

// A 125 mm grid and conservative 195 mm radius leave some leeway for the
// 160 mm walking camera between adjacent samples. Bound the total probe work
// on exhibition-size projects. Direct footprint and door tests always run.
const STEP: f64 = 125.;
const RADIUS: f64 = 195.;
pub(super) struct Routes {
    grid: Vec<Point>,
    free: Vec<bool>,
    width: usize,
    entry: usize,
    destinations: Vec<Vec<usize>>,
}
impl Routes {
    pub(super) fn new(
        level: &Level,
        room: &Room,
        index: usize,
        stairs: &[Stairway],
    ) -> Option<Self> {
        let (lo, hi) = bounds(room.points.iter().copied())?;
        let size = (hi - lo) / STEP;
        let width = (size.x.ceil() as usize).max(1);
        let count = width * (size.y.ceil() as usize).max(1);
        if count > 6400 || count.saturating_mul(level.items.len() + level.walls.len()) > 1_200_000 {
            return None;
        }
        let flights: Vec<_> = stairs
            .iter()
            .filter(|s| s.connects(index) && (s.top_room == room.id || s.bottom_room == room.id))
            .collect();
        let mut landings: Vec<_> = flights.iter().map(|s| s.landing(index)).collect();
        for wall in level.walls.iter().filter(|w| room.boundary.contains(&w.id)) {
            for opening in &wall.openings {
                if opening.kind == OpeningKind::Window
                    || opening.sill > 35.
                    || opening.height < 1800.
                {
                    continue;
                }
                let pos = wall.point(opening.offset);
                let normal = (wall.point(opening.offset + 1.) - wall.point(opening.offset - 1.))
                    .normalize_or_zero()
                    .perp();
                for side in [normal, -normal] {
                    let landing = pos + side * (wall.thickness / 2. + 350.);
                    if inside(landing, &room.points) {
                        landings.push(landing);
                        break;
                    }
                }
            }
        }
        if landings.is_empty() {
            return None;
        }
        let grid: Vec<_> = (0..count)
            .map(|id| {
                lo + (pt((id % width) as f64, (id / width) as f64) + Point::splat(0.5)) * STEP
            })
            .collect();
        let free: Vec<_> = grid
            .iter()
            .map(|&q| {
                inside(q, &room.points)
                    && can_walk(level, q, RADIUS)
                    && !flights.iter().any(|s| s.blocks_path(q, RADIUS))
            })
            .collect();
        let mut entrances = landings.iter().filter_map(|&door| {
            grid.iter()
                .enumerate()
                .filter(|(id, _)| free[*id])
                .map(|(id, &q)| (id, q.distance_squared(door)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|&(_, dist)| dist < 250. * 250.)
                .map(|(id, _)| id)
        });
        let entry = entrances.next()?;
        let destinations = entrances.map(|node| vec![node]).collect();
        let mut routes = Self {
            grid,
            free,
            width,
            entry,
            destinations,
        };
        let reachable = routes.reach(routes.free.clone());
        // Do not demand that a new arrangement repair unrelated existing
        // blockages. Keep the connections that were available before this edit.
        routes.destinations.retain(|d| reachable[d[0]]);
        for item in level
            .items
            .iter()
            .filter(|i| seat(i) && inside(i.pos, &room.points))
        {
            let spots = routes.seat_access(item, &reachable);
            if !spots.is_empty() {
                routes.destinations.push(spots);
            }
        }
        routes.free = reachable;
        Some(routes)
    }
    fn seat_access(&self, item: &Item, clear: &[bool]) -> Vec<usize> {
        let forward = rotate(Point::Y, item.angle.to_radians());
        self.grid
            .iter()
            .enumerate()
            .filter(|(idx, p)| {
                if !clear[*idx] {
                    return false;
                }
                let delta = **p - item.pos;
                let gap = delta.dot(forward) - item.depth * 0.5;
                (RADIUS..=550.).contains(&gap)
                    && delta.dot(forward.perp()).abs() < item.width * 0.44
            })
            .map(|(idx, _)| idx)
            .collect()
    }
    fn reach(&self, mut open: Vec<bool>) -> Vec<bool> {
        let n = self.grid.len();
        let mut reached = vec![false; n];
        if !open[self.entry] {
            return reached;
        }
        let mut stack = vec![self.entry];
        open[self.entry] = false;
        while let Some(here) = stack.pop() {
            reached[here] = true;
            let col = here % self.width;
            for next in [
                if col > 0 { here - 1 } else { n },
                if col + 1 < self.width { here + 1 } else { n },
                here.wrapping_sub(self.width),
                here + self.width,
            ] {
                if next < n && open[next] {
                    open[next] = false;
                    stack.push(next);
                }
            }
        }
        reached
    }
    pub(super) fn preserves(&self, i: &Item) -> bool {
        self.preserves_all(std::slice::from_ref(i))
    }
    pub(super) fn preserves_all(&self, items: &[Item]) -> bool {
        if self.destinations.is_empty() && !items.iter().any(seat) {
            return true;
        }
        let mut clear = self.free.clone();
        for i in items.iter().filter(|i| !i.walkable()) {
            let u = rotate(Point::X, i.angle.to_radians());
            let half = pt(i.width, i.depth) * 0.5;
            for (&q, open) in self.grid.iter().zip(&mut clear) {
                if *open {
                    let v = q - i.pos;
                    let offset = (pt(v.dot(u), v.dot(u.perp())).abs() - half).max(Point::ZERO);
                    *open = offset.length_squared() >= RADIUS * RADIUS;
                }
            }
        }
        let reached = self.reach(clear);
        self.destinations
            .iter()
            .all(|spots| spots.iter().any(|&spot| reached[spot]))
            && items
                .iter()
                .filter(|i| seat(i))
                .all(|i| !self.seat_access(i, &reached).is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corridor_can_bend_around_a_table_but_cannot_be_sealed_off() {
        let mut p = Project::prototype();
        let id = p.id();
        p.levels[0].walls[5]
            .openings
            .push(Opening::new(id, OpeningKind::Passage, 1560.));
        let level = &p.levels[0];
        let room = level
            .rooms
            .iter()
            .find(|r| r.name == "Living room")
            .unwrap();
        let routes = Routes::new(level, room, 0, &[]).unwrap();
        let mut bookcase = make("bookcase", 0, room.center()).unwrap();
        bookcase.angle = 90.;
        assert!(routes.preserves(&bookcase));
        bookcase.width = 2750.;
        assert!(collisions(level, &bookcase).is_empty());
        assert!(!routes.preserves(&bookcase));
    }
}

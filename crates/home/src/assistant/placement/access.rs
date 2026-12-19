//! Candidate checks for circulation. The plan stays freely editable. These
//! constraints apply only while choosing a spot for a suggested furnishing.
use super::*;

mod grid;
use grid::Grid;

/// Dining and office chairs normally pull up to a table. Reserve the
/// approach in front of free-standing seating and working appliances.
fn seat(i: &Item) -> bool {
    matches!(
        i.kind.as_str(),
        "sofa"
            | "chair"
            | "bench"
            | "chaise"
            | "loveseat"
            | "corner-sofa"
            | "sofa-bed"
            | "recliner"
            | "wingback"
            | "rocker"
            | "cane-chair"
            | "patio-chair"
            | "garden-bench"
            | "adirondack"
            | "lounger"
    )
}

fn face(i: &Item) -> (Point, f64) {
    if i.kind == "corner-sofa" {
        // Use the seating in the recess, beside the projecting chaise.
        let mut pads = i.pads();
        if let (Some(back), Some(arm)) = (pads.next(), pads.next()) {
            let width = i.width * 0.5 + (arm.center - i.pos).dot(back.axis) - arm.half.x;
            let left = back.center - back.axis * back.half.x + back.axis.perp() * back.half.y;
            return (left + back.axis * (width * 0.5), width);
        }
    }
    (
        i.pos + rotate(pt(0., i.depth * 0.5), i.angle.to_radians()),
        i.width,
    )
}

pub(super) fn front(i: &Item, other: &Item) -> Option<[Point; 4]> {
    let (width, depth) = match i.kind.as_str() {
        _ if seat(i) => match other.kind.as_str() {
            "coffee" | "nesting" => (0.8, 320.),
            "lamp" | "plant" | "pot" | "fig" | "cactus" | "snake-plant" => (0.9, 620.),
            _ => (0.75, 390.),
        },
        "wardrobe" | "fridge" | "washer" | "dryer" | "laundry-stack" | "pantry" | "dishwasher"
        | "wine-fridge" | "double-fridge" | "oven-tower" | "linen-cupboard" => (0.86, 530.),
        "stove" | "sink" | "basin" | "twin-basin" | "pedestal-basin" | "wall-basin"
        | "utility-sink" | "toilet" | "wall-toilet" | "bidet" => (0.8, 450.),
        // Reserve a standing position at the centre of a worktop. An
        // extra-wide counter can share its ends with a neighbouring run.
        "counter" | "worktop" => ((600. / i.width).min(1.), 450.),
        "bookcase" | "dresser" | "sideboard" | "file-unit" | "drawers-unit" => (0.75, 390.),
        _ => return None,
    };
    let angle = i.angle.to_radians();
    let (origin, w) = face(i);
    Some(rectangle(
        origin + rotate(pt(0., depth * 0.5), angle),
        pt(width * w, depth),
        angle,
    ))
}

pub(super) fn usable(l: &Level, room: &Room, candidate: &Item) -> bool {
    if candidate.walkable() {
        return true;
    }
    if front(candidate, candidate)
        .is_some_and(|zone| zone.iter().any(|&p| !inside(p, &room.points)))
    {
        return false;
    }
    l.items
        .iter()
        .filter(|i| i.id != candidate.id && !i.walkable())
        .all(|i| compatible(i, candidate))
}

pub(super) fn compatible(i: &Item, candidate: &Item) -> bool {
    !front(i, candidate).is_some_and(|zone| candidate.intersects_rect(&zone))
        && !front(candidate, i).is_some_and(|zone| i.intersects_rect(&zone))
}

pub(super) struct Routes {
    grid: Grid,
    free: Vec<bool>,
    entries: Vec<usize>,
    connections: Vec<usize>,
    seats: Vec<(Id, usize)>,
    destinations: Vec<(usize, Vec<usize>)>,
}
impl Routes {
    pub(super) fn new(
        level: &Level,
        room: &Room,
        index: usize,
        stairs: &[Stairway],
    ) -> Option<Self> {
        let flights: Vec<_> = stairs
            .iter()
            .filter(|s| s.connects(index) && (s.top_room == room.id || s.bottom_room == room.id))
            .collect();
        let mut landings: Vec<_> = flights.iter().map(|s| s.landing(index)).collect();
        for wall in level.walls.iter().filter(|w| room.boundary.contains(&w.id)) {
            for opening in &wall.openings {
                if !opening.walkable() {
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
        let grid = Grid::new(room)?;
        let mut free = grid.floor(level, room, &flights);
        let mut connected = vec![0; grid.count];
        let mut entries = Vec::new();
        let mut destinations = Vec::new();
        let doors = landings
            .iter()
            .map(|&door| grid.entrance(door, &free))
            .collect::<Vec<_>>();
        for &entry in doors.iter().flatten() {
            if free[entry] {
                entries.push(entry);
                Self::reach(grid.width, entry, &mut free, &mut connected, entries.len());
            } else {
                destinations.push((connected[entry], vec![entry]));
            }
        }
        if entries.is_empty() {
            return None;
        }
        let mut routes = Self {
            connections: doors
                .into_iter()
                .map(|d| d.map_or(0, |id| connected[id]))
                .collect(),
            seats: Vec::new(),
            grid,
            free: connected.iter().map(|&v| v > 0).collect(),
            entries,
            destinations,
        };
        for item in level
            .items
            .iter()
            .filter(|i| seat(i) && inside(i.pos, &room.points))
        {
            let spots = routes.seat_access(item, &connected);
            if let Some(&first) = spots.first() {
                routes.seats.push((item.id, connected[first]));
                routes.destinations.push((connected[first], spots));
            }
        }
        Some(routes)
    }

    /// Compare complete proposals, including explicit moves and resizes.
    /// Landings may shift to a neighbouring grid point after moving a piece.
    /// Connected components can merge but no original connection may vanish.
    pub(super) fn kept_in(
        &self,
        after: &Level,
        room: &Room,
        index: usize,
        stairs: &[Stairway],
    ) -> bool {
        let Some(next) = Self::new(after, room, index, stairs) else {
            return false;
        };
        if self.connections.len() != next.connections.len() {
            return true;
        }
        let mut to = vec![0; self.entries.len() + 1];
        for (&prev, &now) in self.connections.iter().zip(&next.connections) {
            if prev == 0 {
                continue;
            }
            if now == 0 || (to[prev] != 0 && to[prev] != now) {
                return false;
            }
            to[prev] = now;
        }
        self.seats.iter().all(|&(id, group)| {
            after
                .item(id)
                .is_none_or(|i| !inside(i.pos, &room.points) || i.walkable())
                || next.seats.contains(&(id, to[group]))
        })
    }

    fn seat_access(&self, item: &Item, clear: &[usize]) -> Vec<usize> {
        let forward = rotate(Point::Y, item.angle.to_radians());
        let (origin, width) = face(item);
        let distance = 550_f64.max(self.grid.radius + 200.);
        let extent = Point::splat(width * 0.5 + distance);
        self.grid
            .region(origin - extent, origin + extent)
            .filter(|&(idx, p)| {
                let delta = p - origin;
                // An angled armchair can be approached diagonally around
                // either front corner, but a route to its back is useless.
                let front = delta.dot(forward);
                let side = (delta.dot(forward.perp()).abs() - width * 0.5).max(0.);
                clear[idx] != 0
                    && front >= 0.
                    && side <= self.grid.radius + 125.
                    && (self.grid.radius..=distance).contains(&front.hypot(side))
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    fn reach(width: usize, entry: usize, open: &mut [bool], reached: &mut [usize], group: usize) {
        let n = open.len();
        if !open[entry] {
            return;
        }
        let mut stack = vec![entry];
        open[entry] = false;
        while let Some(here) = stack.pop() {
            reached[here] = group;
            let col = here % width;
            for next in [
                if col > 0 { here - 1 } else { n },
                if col + 1 < width { here + 1 } else { n },
                here.wrapping_sub(width),
                here + width,
            ] {
                if next < n && open[next] {
                    open[next] = false;
                    stack.push(next);
                }
            }
        }
    }
    pub(super) fn preserves(&self, i: &Item) -> bool {
        self.preserves_all(std::slice::from_ref(i))
    }
    pub(super) fn preserves_all(&self, items: &[Item]) -> bool {
        let mut clear = self.free.clone();
        for i in items {
            for pad in i.visitor_pads() {
                self.grid.exclude(pad, &mut clear);
            }
        }
        if !self.entries.iter().all(|&id| clear[id]) {
            return false;
        }
        if self.destinations.is_empty() && !items.iter().any(seat) {
            return true;
        }
        let mut reached = vec![0; self.grid.count];
        for (n, &entry) in self.entries.iter().enumerate() {
            Self::reach(self.grid.width, entry, &mut clear, &mut reached, n + 1);
        }
        self.destinations
            .iter()
            .all(|(group, spots)| spots.iter().any(|&spot| reached[spot] == *group))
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

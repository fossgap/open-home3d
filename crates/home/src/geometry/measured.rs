use super::*;
use crate::{THICKNESS, valid};

/// Turn signed *inside* dimensions into the opposite centreline corner.
/// A shared wall already in the plan supplies its actual thickness. New edges
/// use the project's default. Width runs along plan X, depth along plan Y.
pub fn measured_corner(level: &Level, a: Point, clear: Point) -> Result<Point> {
    if !valid(a) || !valid(clear) || clear.abs().min_element() < 200. {
        return Err("Use inside dimensions of at least 200 mm.".into());
    }
    let sign = clear.signum();
    let mut b = a + clear + sign * THICKNESS;
    for axis in 0..2 {
        let along = 1 - axis;
        let walls = level.walls.iter().filter(|w| {
            if w.arc != 0. || (w.a[axis] - w.b[axis]).abs() > JOIN {
                return false;
            }
            let end = a[along] + clear[along];
            let length = w.a[along].max(w.b[along]).min(a[along].max(end))
                - w.a[along].min(w.b[along]).max(a[along].min(end));
            length > JOIN
        });
        let start = walls
            .clone()
            .find(|w| (w.a[axis] - a[axis]).abs() <= JOIN)
            .map_or(THICKNESS, |w| w.thickness);
        let far = a[axis] + clear[axis] + sign[axis] * start * 0.5;
        let end = walls
            .filter_map(|w| {
                let face = w.a[axis] - sign[axis] * w.thickness * 0.5;
                ((face - far).abs() <= JOIN).then_some(w.a[axis])
            })
            .next();
        b[axis] = end.unwrap_or(far + sign[axis] * THICKNESS * 0.5);
    }
    if !valid(b) {
        return Err("The far corner is outside the plan.".into());
    }
    Ok(b)
}

impl Project {
    /// Detect the actual face before publishing the edit. A crossing partition,
    /// mixed wall widths or an occupied outline may make exact dimensions
    /// impossible. Do not silently substitute a smaller room.
    pub(crate) fn measured_room(&mut self, level: usize, a: Point, clear: Point) -> Result<Id> {
        let b = measured_corner(self.levels.get(level).ok_or("Unknown floor")?, a, clear)?;
        let mut next = self.clone();
        let walls = next.levels[level].walls.len();
        next.room_rect(level, a, b)?;
        if next.levels[level].walls.len() == walls {
            return Err("There is already a room here. Choose another corner.".into());
        }
        let size = clear.abs();
        let room = next.levels[level]
            .rooms
            .iter()
            .find(|r| {
                if r.boundary.is_empty() || !inside((a + b) * 0.5, &r.points) {
                    return false;
                }
                let Some((lo, hi)) = bounds(r.points.iter().copied()) else {
                    return false;
                };
                (size - (hi - lo)).abs().max_element() <= JOIN
                    && ((hi.x - lo.x) * (hi.y - lo.y) - signed_area(&r.points).abs()).abs() < 1.
            })
            .ok_or(
                "A wall crosses this room or has an incompatible thickness. Choose another corner.",
            )?;
        let id = room.id;
        next.validate()?;
        *self = next;
        Ok(id)
    }
}

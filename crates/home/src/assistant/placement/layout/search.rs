use super::*;

/// A furnishing pattern has local x running along the back of the first
/// piece and positive y facing into the room. Test it as one candidate.
pub(super) struct Search<'a> {
    pub level: &'a Level,
    pub room: &'a Room,
    pub variant: usize,
    index: usize,
    stairs: &'a [Stairway],
    routes: Option<access::Routes>,
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub origin: Point,
    pub angle: f64,
}

impl Pose {
    fn place(self, dest: &mut [Item], pattern: &[Item]) {
        for (i, p) in dest.iter_mut().zip(pattern) {
            i.pos = self.origin + rotate(p.pos, self.angle.to_radians());
            i.angle = (p.angle + self.angle).rem_euclid(360.);
        }
    }
}

impl<'a> Search<'a> {
    pub fn new(
        level: &'a Level,
        room: &'a Room,
        variant: usize,
        index: usize,
        stairs: &'a [Stairway],
    ) -> Self {
        Self {
            level,
            room,
            variant,
            index,
            stairs,
            routes: access::Routes::new(level, room, index, stairs),
        }
    }

    fn accepts(&self, i: &Item) -> bool {
        i.fits_room(self.room)
            && clear_entry(self.level, i)
            && access::usable(self.level, self.room, i)
            && clearance(self.level, self.index, i, self.stairs).is_empty()
    }

    fn clear(&self, items: &[Item]) -> bool {
        items.iter().all(|i| self.accepts(i))
            && self.routes.as_ref().is_none_or(|r| r.preserves_all(items))
    }

    pub fn fit(
        &self,
        pattern: &[Item],
        poses: impl IntoIterator<Item = Pose>,
    ) -> Option<Vec<Item>> {
        if pattern.is_empty()
            || pattern.iter().enumerate().any(|(i, a)| {
                pattern[..i]
                    .iter()
                    .any(|b| a.overlaps_item(b) || !access::compatible(a, b))
            })
        {
            return None;
        }
        let mut group = pattern.to_vec();
        for pose in poses {
            pose.place(&mut group, pattern);
            if self.clear(&group) {
                return Some(group);
            }
        }
        None
    }

    fn sides(&self) -> Vec<(Point, Point)> {
        let reverse = signed_area(&self.room.points) < 0.;
        let mut sides = edges(&self.room.points)
            .map(|(a, b)| if reverse { (b, a) } else { (a, b) })
            .collect::<Vec<_>>();
        sides.sort_by(|(a, b), (c, d)| c.distance_squared(*d).total_cmp(&a.distance_squared(*b)));
        sides.truncate(32);
        sides
    }

    /// The actual inset boundary can have any heading, including the
    /// return inside an L. Try offsets on every long enough segment.
    pub fn wall(&self, pattern: &[Item], preferred: f64) -> Option<Vec<Item>> {
        let (lo, hi) = bounds(pattern.iter().flat_map(Item::points))?;
        let mut poses = vec![];
        let target = Point::from_angle(preferred.to_radians());
        for (a, b) in self.sides() {
            let axis = (b - a).normalize_or_zero();
            let start = 18. - lo.x;
            let end = a.distance(b) - hi.x - 18.;
            if end < start {
                continue;
            }
            let edge = (start + end) * 0.5;
            let mut ideal = edge;
            if self.variant % 5 == 4 {
                ideal += (end - start) * 0.38;
            }
            let mut offsets = slots(start, end, ideal);
            let back = a + axis.perp() * (18. - lo.y);
            beside(&mut offsets, self.level, pattern, back, axis, start, end);
            for along in offsets {
                let origin = a + axis * along + axis.perp() * (18. - lo.y);
                let angle = axis.to_angle().to_degrees();
                let cost = (1. - axis.dot(target)) * 3500. + (ideal - along).abs();
                poses.push((cost, Pose { origin, angle }));
            }
        }
        poses.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.fit(pattern, poses.into_iter().map(|(_, p)| p))
    }

    /// Translate a dining group as a whole in a frame parallel to a real
    /// wall. Try both orientations and prefer space on all sides for chairs.
    pub fn center(&self, pattern: &[Item]) -> Option<Vec<Item>> {
        let (lo, hi) = bounds(pattern.iter().flat_map(Item::points))?;
        let mut poses = Vec::new();
        let mut headings = Vec::<Point>::new();
        for (a, b) in self.sides() {
            let unit = (b - a).normalize_or_zero();
            if unit == Point::ZERO || headings.iter().any(|v| v.dot(unit).abs() > 0.999) {
                continue;
            }
            headings.extend([unit, unit.perp()]);
            if headings.len() >= 8 {
                break;
            }
        }
        if !headings.is_empty() && matches!(self.variant % 5, 1 | 3) {
            headings.rotate_left(1);
        }
        for (order, axis) in headings.into_iter().enumerate() {
            let angle = axis.to_angle();
            let local = |v: Point| rotate(v, -angle);
            let (a, b) = bounds(self.room.points.iter().copied().map(local))?;
            let start = a - lo + Point::splat(35.);
            let end = b - hi - Point::splat(35.);
            if (end - start).min_element() < 0. {
                continue;
            }
            let offset = [
                Point::ZERO,
                Point::ZERO,
                pt(-0.2, 0.),
                pt(0.2, -0.2),
                pt(0.25, 0.12),
            ][self.variant % 5];
            let ideal = (local(self.room.center()) + offset * (end - start)).clamp(start, end);
            for x in slots(start.x, end.x, ideal.x) {
                for y in slots(start.y, end.y, ideal.y) {
                    let pos = pt(x, y);
                    let edge = (pos - start).min(end - pos).min_element();
                    let cost =
                        pos.distance(ideal) + (290. - edge).max(0.) * 4. + order as f64 * 115.;
                    poses.push((
                        cost,
                        Pose {
                            origin: rotate(pos, angle),
                            angle: angle.to_degrees(),
                        },
                    ));
                }
            }
        }
        poses.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.fit(pattern, poses.into_iter().take(360).map(|(_, p)| p))
    }
}

pub(super) fn preferred(variant: usize) -> f64 {
    [0., 90., 180., 270., 0.][variant % 5]
}

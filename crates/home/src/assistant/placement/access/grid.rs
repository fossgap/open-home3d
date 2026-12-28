use super::*;
use crate::footprint::Pad;

/// A scanline fill avoids testing every boundary and obstacle at every
/// point. Keep the 125 mm grid up to about 2,000 m². On larger floors
/// inflate the radius so a straight step between samples still clears a
/// circular 160 mm visitor at the midpoint.
pub(super) struct Grid {
    start: Point,
    pub(super) pitch: f64,
    pub width: usize,
    pub count: usize,
    pub radius: f64,
}

impl Grid {
    pub fn new(room: &Room) -> Option<Self> {
        let (lo, hi) = bounds(room.points.iter().copied())?;
        Some(Self::between(lo, hi, 125., 195.))
    }

    pub(super) fn between(lo: Point, hi: Point, mut pitch: f64, radius: f64) -> Self {
        let size = hi - lo;
        loop {
            let width = ((size.x / pitch).ceil() as usize).max(1);
            let height = ((size.y / pitch).ceil() as usize).max(1);
            let count = width * height;
            if count <= 131_072 {
                return Self {
                    start: lo + Point::splat(pitch * 0.5),
                    pitch,
                    width,
                    count,
                    radius: (pitch * 0.5).hypot(160.).max(radius),
                };
            }
            pitch *= ((count as f64 / 131_072.).sqrt() * 1.01).max(1.02);
        }
    }

    pub(super) fn pos(&self, id: usize) -> Point {
        self.start + pt((id % self.width) as f64, (id / self.width) as f64) * self.pitch
    }

    pub fn interior(&self, room: &Room) -> Vec<bool> {
        let mut inside = vec![false; self.count];
        let mut crossings = Vec::new();
        let col = |x: f64| (((x - self.start.x) / self.pitch).ceil() as usize).min(self.width);
        for row in (0..self.count).step_by(self.width) {
            let y = self.pos(row).y;
            crossings.clear();
            for (a, b) in room.edges() {
                if (a.y > y) != (b.y > y) {
                    crossings.push(col((b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x));
                }
            }
            crossings.sort_unstable();
            for pair in crossings.chunks_exact(2) {
                inside[row + pair[0]..row + pair[1]].fill(true);
            }
        }
        inside
    }

    pub fn region(&self, lo: Point, hi: Point) -> impl Iterator<Item = (usize, Point)> + '_ {
        let min = ((lo - self.start) / self.pitch).ceil().max(Point::ZERO);
        let max = ((hi - self.start) / self.pitch + Point::ONE)
            .floor()
            .max(Point::ZERO);
        let end = (max.x as usize).min(self.width);
        (min.y as usize..(max.y as usize).min(self.count / self.width)).flat_map(move |row| {
            (min.x as usize..end).map(move |col| {
                let idx = row * self.width + col;
                (idx, self.pos(idx))
            })
        })
    }

    pub fn exclude(&self, pad: Pad, open: &mut [bool]) {
        let extent = pad.axis.abs() * pad.half.x
            + pad.axis.perp().abs() * pad.half.y
            + Point::splat(self.radius);
        for (i, p) in self.region(pad.center - extent, pad.center + extent) {
            if open[i] && pad.blocks(p, self.radius) {
                open[i] = false
            }
        }
    }

    pub fn floor(&self, level: &Level, room: &Room, flights: &[&Stairway]) -> Vec<bool> {
        let mut free = self.interior(room);
        let cuts = level.through_cuts();
        for (a, b) in cuts
            .voids(level)
            .iter()
            .flat_map(|region| region.rings())
            .flat_map(edges)
        {
            self.exclude(Pad::beam(a, b, 0.), &mut free);
        }
        for pad in level.visitor_pads(&cuts) {
            self.exclude(pad, &mut free);
        }
        for f in flights {
            if f.has_underpass() && level.item(f.item).is_some() {
                for part in f.low_parts() {
                    self.exclude(part, &mut free);
                }
                continue;
            }
            if let Some((a, b)) = bounds(f.outline.iter().copied()) {
                let r = Point::splat(self.radius);
                for (idx, q) in self.region(a - r, b + r) {
                    if free[idx] && f.blocks_path(q, self.radius) {
                        free[idx] = false
                    }
                }
            }
        }
        free
    }

    pub fn entrance(&self, door: Point, free: &[bool]) -> Option<usize> {
        let r = Point::splat(250_f64.max(self.pitch * 0.8));
        self.region(door - r, door + r)
            .filter(|&(id, _)| free[id])
            .map(|(id, q)| (id, q.distance_squared(door)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|&(_, dist)| dist < r.x * r.x)
            .map(|(id, _)| id)
    }
}

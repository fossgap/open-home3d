//! Clip the physical tile pattern to a finished polygon, including cutouts.
use super::*;

impl Surface {
    pub fn tile_lines<'a>(
        &self,
        rings: impl Iterator<Item = &'a [Point]>,
        min_pitch: f64,
    ) -> Vec<[Point; 2]> {
        let Some(size) = self.piece_size() else {
            return vec![];
        };
        let boards = self.is_plank_floor();
        if !boards
            && !matches!(
                self.finish,
                Finish::Tile | Finish::Marble | Finish::Terrazzo | Finish::Mosaic
            )
        {
            return vec![];
        }
        let repeat = Point::from(self.repeat.unwrap_or([1000.; 2]).map(f64::from));
        let map = self.mapping.unwrap_or_default();
        let pitch = Point::from(size);
        if pitch.min_element() < min_pitch.max(1.) {
            return vec![];
        }
        let offset = Point::from(map.offset.map(f64::from)) * repeat;
        let rotation = Point::from_angle((map.angle as f64).to_radians());
        let local = |v: Point| pt(rotation.dot(v - offset), rotation.perp_dot(v - offset));
        let segments = rings
            .flat_map(edges)
            .map(|(a, b)| (local(a), local(b)))
            .collect::<Vec<_>>();
        let Some((lo, hi)) = bounds(segments.iter().map(|(a, _)| *a)) else {
            return vec![];
        };
        let count = ((hi - lo) / pitch).ceil();
        let scans = if boards {
            (count.x + 2.) * (count.y + 2.)
        } else {
            count.x + count.y
        };
        if count.max_element() > 400. || scans * segments.len() as f64 > 250_000. {
            return vec![];
        }
        let mut lines = vec![];
        for k in 0..2 {
            let u = 1 - k;
            // End joints span only their own course, even at holes and
            // concave returns. Continuous edges use a single full-size band.
            let staggered = boards && k == 0;
            let first = (lo.y / pitch.y).floor() as i64;
            let bands = if staggered { count.y as i64 + 1 } else { 1 };
            for row in first..first + bands {
                let (shift, start, end) = if staggered {
                    (
                        Self::plank_shift(row),
                        row as f64 * pitch.y,
                        (row + 1) as f64 * pitch.y,
                    )
                } else {
                    (0., lo[u], hi[u])
                };
                let origin = ((lo[k] / pitch[k] - shift).floor() + shift) * pitch[k];
                for index in 1..=count[k] as usize {
                    let coordinate = origin + index as f64 * pitch[k];
                    if coordinate >= hi[k] - 0.01 {
                        break;
                    }
                    let mut hits = segments
                        .iter()
                        .filter(|(a, b)| (a[k] > coordinate) != (b[k] > coordinate))
                        .map(|(a, b)| a.lerp(*b, (coordinate - a[k]) / (b[k] - a[k]))[u])
                        .collect::<Vec<_>>();
                    hits.sort_by(f64::total_cmp);
                    for interval in hits.chunks_exact(2) {
                        let world = |x| {
                            offset
                                + rotation.rotate(if k == 0 {
                                    pt(coordinate, x)
                                } else {
                                    pt(x, coordinate)
                                })
                        };
                        let a = interval[0].max(start);
                        let b = interval[1].min(end);
                        if b - a > 0.01 {
                            lines.push([world(a), world(b)]);
                            if lines.len() >= 2048 {
                                return vec![];
                            }
                        }
                    }
                }
            }
        }
        lines
    }
}

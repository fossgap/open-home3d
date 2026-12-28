//! Clip the physical tile pattern to a finished polygon, including cutouts.
use super::*;

impl Surface {
    pub fn tile_lines<'a>(
        &self,
        rings: impl Iterator<Item = &'a [Point]>,
        min_pitch: f64,
    ) -> Vec<[Point; 2]> {
        let Some([columns, rows]) = self.finish.tiles() else {
            return vec![];
        };
        if !matches!(
            self.finish,
            Finish::Tile | Finish::Marble | Finish::Terrazzo | Finish::Mosaic
        ) {
            return vec![];
        }
        let repeat = Point::from(self.repeat.unwrap_or([1000.; 2]).map(f64::from));
        let map = self.mapping.unwrap_or_default();
        let pitch = repeat * map.scale as f64 / pt(columns as f64, rows as f64);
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
        if count.max_element() > 400. || (count.x + count.y) * segments.len() as f64 > 250_000. {
            return vec![];
        }
        let mut lines = vec![];
        for k in 0..2 {
            let u = 1 - k;
            let origin = (lo[k] / pitch[k]).floor() * pitch[k];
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
                    if interval[1] - interval[0] > 0.01 {
                        lines.push([world(interval[0]), world(interval[1])]);
                        if lines.len() >= 2048 {
                            return vec![];
                        }
                    }
                }
            }
        }
        lines
    }
}

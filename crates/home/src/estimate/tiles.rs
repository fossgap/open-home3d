//! Count tiles touched by a polygon with holes, without visiting each tile.
//! Split at grid rows and vertex heights. In each band the edges are linear,
//! so the projection of each filled interval on X is known at its two ends.
use super::*;

pub(super) fn count(rings: &[Vec<Point>], tile: [f64; 2], budget: &mut usize) -> Option<u64> {
    grid(rings, tile, budget, false, false)
}

/// In pattern space each grid cell is again an axis-aligned rectangle.
/// A user-specified origin carries through the polygon, voids and wall cuts.
pub(super) fn count_mapped(
    mut rings: Vec<Vec<Point>>,
    tile: [f64; 2],
    budget: &mut usize,
    s: &Surface,
    work: Work,
) -> Option<u64> {
    let boards = s.is_plank_floor();
    if s.mapping.is_none() && !boards && s.product.is_none() {
        return count(&rings, tile, budget);
    }
    let map = s.mapping.unwrap_or_default();
    let repeat = Point::from(s.repeat.unwrap_or([1000.; 2]).map(f64::from));
    let offset = Point::from(map.offset.map(f64::from)) * repeat;
    let axis = Point::from_angle(-(map.angle as f64).to_radians());
    for p in rings.iter_mut().flatten() {
        if work == Work::Wall {
            p.y = -p.y
        }
        *p = axis.rotate(*p - offset);
    }
    grid(&rings, tile, budget, true, boards)
}

fn grid(
    rings: &[Vec<Point>],
    tile: [f64; 2],
    budget: &mut usize,
    aligned: bool,
    boards: bool,
) -> Option<u64> {
    let (mut lo, hi) = bounds(rings.first()?.iter().copied())?;
    let size = Point::from(tile);
    if aligned {
        lo = (lo / size).floor() * size;
    }
    let first_course = (lo.y / size.y).round() as i64;
    let rows = ceil((hi.y - lo.y) / size.y);
    let count = rings.iter().map(Vec::len).sum::<usize>();
    let cost = (rows as usize).saturating_add(count).saturating_mul(count);
    if cost > *budget {
        return None;
    }
    *budget -= cost;
    let mut breaks = Vec::with_capacity(rows as usize + count + 1);
    breaks.extend((0..rows).map(|j| lo.y + size.y * j as f64));
    let mut segments = Vec::with_capacity(count);
    for poly in rings {
        for (a, b) in edges(poly) {
            breaks.push(a.y);
            if a.y != b.y {
                segments.push(if a.y < b.y { (a, b) } else { (b, a) })
            }
        }
    }
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let mut total = 0;
    let mut previous = 0;
    let mut ranges = vec![];
    let mut crossings = vec![];
    for pair in breaks.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let y = 0.5 * (y0 + y1);
        let row = ((y - lo.y) / size.y).floor() as u64;
        if row != previous {
            total += merge(&mut ranges);
            previous = row;
        }
        crossings.clear();
        for &(a, b) in &segments {
            if y < a.y || y >= b.y {
                continue;
            }
            let shift = if boards {
                Surface::plank_shift(first_course + row as i64)
            } else {
                0.
            };
            let x = |t: f64| (a.x - lo.x + (b.x - a.x) * (t - a.y) / (b.y - a.y)) / size.x - shift;
            crossings.push([x(y), x(y0), x(y1)]);
        }
        crossings.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for band in crossings.chunks_exact(2) {
            let (left, right) = (band[0], band[1]);
            if right[0] - left[0] < 1e-10 {
                continue;
            }
            let x0 = (left[1].min(left[2]) + 1e-9).floor() as i64;
            let x1 = (right[1].max(right[2]) - 1e-9).ceil() as i64;
            if x1 > x0 {
                ranges.push((x0, x1))
            }
        }
    }
    Some(total + merge(&mut ranges))
}
fn merge(ranges: &mut Vec<(i64, i64)>) -> u64 {
    ranges.sort_unstable();
    let mut last = i64::MIN;
    let mut n = 0;
    for (a, b) in ranges.drain(..) {
        if b > last {
            n += (b - a.max(last)) as u64;
            last = b;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_grids_ignore_holes_and_count_cut_edges_once() {
        let room = rectangle(pt(500., 500.), Point::splat(1000.), 0.).to_vec();
        let hole = rectangle(pt(500., 500.), Point::splat(500.), 0.).to_vec();
        let mut budget = 5000;
        assert_eq!(
            count(&[room.clone(), hole], [250., 250.], &mut budget),
            Some(12)
        );
        assert_eq!(count(&[room], [310., 250.], &mut budget), Some(16));
        let triangle = vec![pt(0., 0.), pt(1000., 0.), pt(0., 1000.)];
        assert_eq!(
            count(std::slice::from_ref(&triangle), [250., 250.], &mut budget),
            Some(10)
        );
        assert_eq!(count(&[triangle], [1., 1.], &mut 0), None);
    }
}

//! Exact orthographic visibility. A projected triangle carries a linear
//! depth function. Subtract the region in which each overlapping triangle
//! is closer, retaining vector edges, including through a door or window.
use super::*;
use glam::DVec3;
const EPS: f64 = 1e-6;
type Polygon = Vec<Point>;
pub(super) struct Face {
    poly: Polygon,
    lo: Point,
    hi: Point,
    near: f64,
    far: f64,
    depth: DVec3,
    color: Paint,
}
impl Face {
    pub fn new(vertices: &[DVec3], color: Paint) -> Option<Self> {
        if vertices.len() < 3 {
            return None;
        }
        let mut poly: Polygon = vertices.iter().map(|p| p.truncate()).collect();
        let area = signed_area(&poly);
        if area.abs() < 0.01 {
            return None;
        }
        if area < 0. {
            poly.reverse()
        }
        let (lo, hi) = bounds(poly.iter().copied())?;
        let mut near = f64::NEG_INFINITY;
        let mut far = f64::INFINITY;
        for v in vertices {
            near = near.max(v.z);
            far = far.min(v.z);
        }
        let a = vertices[0];
        let normal = vertices[1..]
            .windows(2)
            .map(|p| (p[0] - a).cross(p[1] - a))
            .max_by(|a, b| a.z.abs().total_cmp(&b.z.abs()))?;
        if normal.z.abs() < EPS {
            return None;
        }
        let depth = DVec3::new(-normal.x, -normal.y, normal.dot(a)) / normal.z;
        Some(Self {
            poly,
            lo,
            hi,
            near,
            far,
            depth,
            color,
        })
    }
    fn overlaps(&self, o: &Face) -> bool {
        self.far <= o.near + EPS && (self.hi.min(o.hi) - self.lo.max(o.lo)).min_element() > EPS
    }
    /// At intersections with a sloping plane the occluding region may be
    /// only part of the second face. Stable input order breaks coplanar ties.
    fn occluder<'a>(&self, o: &'a Face, tie: bool) -> std::borrow::Cow<'a, [Point]> {
        use std::borrow::Cow;
        if o.far > self.near + EPS {
            return Cow::Borrowed(&o.poly);
        }
        let difference = o.depth - self.depth;
        let side = |p: Point| difference.dot(p.extend(1.0)) + if tie { EPS } else { -EPS };
        if o.poly.iter().all(|&p| side(p) > 0.) {
            return Cow::Borrowed(&o.poly);
        }
        if o.poly.iter().all(|&p| side(p) <= 0.) {
            return Cow::Borrowed(&[]);
        }
        Cow::Owned(clip(&o.poly, side))
    }
}
fn clip(polygon: &[Point], distance: impl Fn(Point) -> f64) -> Polygon {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (a, b) in edges(polygon) {
        let s = distance(a);
        let t = distance(b);
        if s >= 0. {
            out.push(a)
        }
        if (s > 0. && t < 0.) || (s < 0. && t > 0.) {
            out.push(a.lerp(b, s / (s - t)))
        }
    }
    out
}
fn separate(a: &[Point], b: &[Point]) -> bool {
    edges(a).any(|(x, y)| {
        let d = y - x;
        d.length_squared() > EPS && b.iter().all(|q| d.perp_dot(*q - x) <= EPS)
    })
}
fn subtract(mut polygon: Polygon, occluder: &[Point], result: &mut Vec<Polygon>) {
    if separate(occluder, &polygon) || separate(&polygon, occluder) {
        result.push(polygon);
        return;
    }
    for (a, b) in edges(occluder) {
        let d = b - a;
        let side = |p: Point| d.perp_dot(p - a);
        if polygon.iter().all(|&p| side(p) >= -EPS) {
            continue;
        }
        let kept = clip(&polygon, |p| -side(p));
        if kept.len() >= 3 && signed_area(&kept) > 0.001 {
            result.push(kept)
        }
        polygon = clip(&polygon, side);
        if polygon.len() < 3 {
            return;
        }
    }
}
const RES: usize = 64;
const COMPLEX: &str =
    "The vector view is too complex. Choose one storey or hide the furniture layer.";
pub(super) fn draw(d: &mut Drawing, faces: &[Face], lo: Point, hi: Point) -> Result<()> {
    let scale = Point::splat(RES as f64) / (hi - lo).max(Point::ONE);
    let cells = |f: &Face| {
        let first = ((f.lo - lo) * scale)
            .floor()
            .clamp(Point::ZERO, Point::splat((RES - 1) as f64))
            .as_uvec2();
        let last = ((f.hi - lo) * scale)
            .floor()
            .clamp(Point::ZERO, Point::splat((RES - 1) as f64))
            .as_uvec2();
        (first.y..=last.y)
            .flat_map(move |y| (first.x..=last.x).map(move |x| x as usize + RES * y as usize))
    };
    let mut grid = vec![Vec::<usize>::new(); RES * RES];
    let mut entries = 0;
    let mut order: Vec<_> = (0..faces.len()).collect();
    order.sort_by(|&a, &b| faces[b].near.total_cmp(&faces[a].near));
    for &i in &order {
        for cell in cells(&faces[i]) {
            entries += 1;
            if entries > 8_000_000 {
                return Err(COMPLEX.into());
            }
            grid[cell].push(i);
        }
    }
    let mut seen = vec![usize::MAX; faces.len()];
    let mut checks = 0_u64;
    let mut work = 0_u64;
    let mut visible = Vec::new();
    let mut next = Vec::new();
    for &index in order.iter().rev() {
        let f = &faces[index];
        visible.clear();
        visible.push(f.poly.clone());
        'cells: for cell in cells(f) {
            for &j in &grid[cell] {
                checks += 1;
                if checks > 125_000_000 {
                    return Err(COMPLEX.into());
                }
                let other = &faces[j];
                if other.near + EPS < f.far {
                    break;
                }
                if j == index || seen[j] == index {
                    continue;
                }
                seen[j] = index;
                if !f.overlaps(other) {
                    continue;
                }
                let closer = f.occluder(other, index < j);
                if closer.len() < 3 {
                    continue;
                }
                work += visible.len() as u64;
                if work > 12_000_000 || visible.len() > 20_000 {
                    return Err(COMPLEX.into());
                }
                for poly in visible.drain(..) {
                    subtract(poly, &closer, &mut next);
                }
                std::mem::swap(&mut visible, &mut next);
                if visible.is_empty() {
                    break 'cells;
                }
            }
        }
        // A hairline in the fill colour seals antialiasing gaps between
        // adjacent vector polygons in PDF and SVG viewers.
        for poly in &visible {
            if d.marks.len() > 250_000 {
                return Err(COMPLEX.into());
            }
            d.path(poly, Some(f.color), f.color, 0.062);
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_faces_split_on_the_depth_line() {
        let side = |s: f64, c: Paint| {
            Face::new(
                &[
                    DVec3::new(0., 0., -s),
                    DVec3::new(10., 0., s),
                    DVec3::new(10., 10., s),
                    DVec3::new(0., 10., -s),
                ],
                c,
            )
            .unwrap()
        };
        let mut d = Drawing {
            page: pt(10., 10.),
            scale: 1.,
            offset: Point::ZERO,
            marks: vec![],
        };
        draw(
            &mut d,
            &[side(1., INK), side(-1., DIM)],
            Point::ZERO,
            pt(10., 10.),
        )
        .unwrap();
        assert_eq!(d.marks.len(), 2);
        for mark in d.marks {
            let Mark::Path { points, fill, .. } = mark else {
                panic!()
            };
            assert!((signed_area(&points) - 50.).abs() < 0.001);
            assert!(points.iter().all(|p| if fill == Some(INK) {
                p.x >= 4.999
            } else {
                p.x <= 5.001
            }));
        }
    }
}

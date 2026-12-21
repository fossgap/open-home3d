use super::*;
use glam::{DVec3, Vec3};
use visibility::Face;

pub(super) struct Projection {
    pub lo: Point,
    pub hi: Point,
    faces: Vec<Face>,
    outlines: Vec<[Point; 2]>,
    walls: Vec<[Point; 4]>,
}

struct Frame {
    right: Point,
    toward: Point,
    cut: Option<f64>,
}
impl Frame {
    fn new(p: &Project, idx: usize, paper: Paper, info: Info) -> Self {
        let (_, angle, pos) = info.cut(paper);
        let direction = match info.view {
            SheetView::North => 180.,
            SheetView::East => -90.,
            SheetView::West => 90.,
            _ => 0.,
        };
        let section = info.view == SheetView::Section;
        let right = Point::from_angle(
            if section {
                angle
            } else {
                p.sun.north + direction
            }
            .to_radians(),
        );
        let toward = right.perp();
        let cut = section.then(|| {
            let (lo, hi) = plan_bounds(p, idx, info.all);
            cut_depth(lo, hi, toward, pos)
        });
        Self { right, toward, cut }
    }
    fn transform(&self, v: Vec3) -> DVec3 {
        let p = scene::on_plan(v);
        DVec3::new(p.dot(self.right), -1000. * v.y as f64, p.dot(self.toward))
    }
}
/// Clip against the chosen section, retaining the segment in the cutting
/// plane for the foreground outline. Depth increases toward the reader.
fn behind(tri: [DVec3; 3], depth: f64, outlines: &mut Vec<[Point; 2]>) -> Vec<DVec3> {
    let mut result = Vec::with_capacity(4);
    let mut cut = Vec::with_capacity(2);
    for j in 0..3 {
        let (a, b) = (tri[j], tri[(j + 1) % 3]);
        if a.z <= depth {
            result.push(a)
        }
        if (a.z <= depth) != (b.z <= depth) {
            let hit = a.lerp(b, (depth - a.z) / (b.z - a.z));
            result.push(hit);
            cut.push(hit.truncate());
        }
    }
    if cut.len() == 2 && cut[0].distance(cut[1]) > 0.1 {
        outlines.push([cut[0], cut[1]])
    }
    result
}
impl Projection {
    pub fn new(p: &Project, idx: usize, paper: Paper, info: Info) -> Result<Self> {
        let basis = Frame::new(p, idx, paper, info);
        let scene = if info.all {
            scene::Scene::all_levels(p)
        } else {
            scene::Scene::build(p, idx)
        };
        let mut lo = Point::splat(f64::INFINITY);
        let mut hi = Point::splat(f64::NEG_INFINITY);
        let mut faces = Vec::new();
        let mut outlines = Vec::new();
        let mut walls = Vec::new();
        for part in &scene.parts {
            for t in part.vertices.chunks_exact(3) {
                let tri = [t[0].position, t[1].position, t[2].position].map(|v| basis.transform(v));
                for v in tri {
                    lo = lo.min(v.truncate());
                    hi = hi.max(v.truncate());
                }
                let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
                let vertices;
                let visible = if let Some(cut) = basis.cut {
                    if tri.iter().all(|v| v.z > cut) {
                        continue;
                    }
                    vertices = behind(tri, cut, &mut outlines);
                    &vertices[..]
                } else {
                    &tri[..]
                };
                // Back faces are kept for thin, two-sided materials and open
                // solids. Face lighting is fixed in sheet coordinates.
                let n = if n.z < 0. { -n } else { n };
                let light = n.dot(DVec3::new(-0.42, -0.49, 0.77)).max(0.);
                let color = scene::shade(t[0].color, (0.694 + 0.331 * light) as f32);
                let paint = scene::tint(
                    color,
                    [255; 3],
                    if basis.cut.is_some() { 0.28 } else { 0.088 },
                );
                if let Some(face) = Face::new(visible, paint) {
                    if faces.len() >= 400_000 {
                        return Err("The sheet exceeds 400,000 projected faces. Print a single level or hide the furniture layer.".into());
                    }
                    faces.push(face);
                }
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Err("Show some walls or furniture before drawing a vertical view.".into());
        }

        for l in levels(p, idx, info.all) {
            let floor = if info.all { l.elevation } else { 0. };
            if !l.layers[0].hidden
                && let Some(cut) = basis.cut
            {
                let cuts = p.through_cuts(l);
                for w in &l.walls {
                    for mut cell in cuts.cells(w) {
                        let (a, b, n) = scene::wall_span(w, &mut cell);
                        let mut hits = Vec::new();
                        for (v, u) in edges(&[a - n, b - n, b + n, a + n]) {
                            let d = v.dot(basis.toward) - cut;
                            let e = u.dot(basis.toward) - cut;
                            let q = if d.abs() < 0.0001 {
                                v
                            } else if d * e < 0. {
                                v.lerp(u, d / (d - e))
                            } else {
                                continue;
                            };
                            let t = ((q - a).dot(b - a) / a.distance_squared(b).max(0.001))
                                .clamp(0., 1.);
                            let height = cell.top[0] + (cell.top[1] - cell.top[0]) * t;
                            let base = cell.bottom + (cell.end_bottom - cell.bottom) * t;
                            hits.push((pt(q.dot(basis.right), -floor - height), -floor - base));
                        }
                        hits.sort_by(|x, y| x.0.x.total_cmp(&y.0.x));
                        if let (Some((a, y1)), Some((b, y2))) = (hits.first(), hits.last())
                            && b.x - a.x > 0.01
                        {
                            walls.push([pt(a.x, *y1), *a, *b, pt(b.x, *y2)]);
                        }
                    }
                }
            }
            let level_y = floor;
            lo.y = lo.y.min(-level_y);
            hi.y = hi.y.max(-level_y);
        }
        Ok(Self {
            lo,
            hi,
            faces,
            outlines,
            walls,
        })
    }
    pub fn draw(self, d: &mut Drawing, p: &Project, info: Info) -> Result<()> {
        visibility::draw(d, &self.faces, self.lo, self.hi)?;
        let s = d.scale;
        for line in self.outlines {
            d.path(&line, None, INK, 0.202)
        }
        for [a, b, c, e] in self.walls {
            d.path(&[a, b, c, e], Some([66, 82, 99]), INK, 0.298);
            // Diagonal hatching is spaced in paper units, so the pattern
            // reads at the same density for floor details and entire houses.
            let polygon = [a, b, c, e];
            let mut u = (b.x + b.y).min(c.x + c.y) + 2. * s;
            while u < e.x + e.y {
                let mut hits = vec![];
                for (p, q) in edges(&polygon) {
                    let t = p.x + p.y - u;
                    let v = q.x + q.y - u;
                    if (t <= 0.) != (v <= 0.) {
                        hits.push(p.lerp(q, t / (t - v)))
                    }
                }
                if hits.len() == 2 {
                    d.path(&hits, None, [198, 205, 214], 0.116)
                }
                u += 2. * s;
            }
        }
        let (lo, hi) = (self.lo, self.hi);
        let base = hi.y + s * 8.;
        d.dimension(pt(lo.x, base), pt(hi.x, base), p.imperial);
        d.dimension(pt(lo.x - 9. * s, lo.y), pt(lo.x - 9. * s, hi.y), p.imperial);
        for y in [lo.y, hi.y] {
            d.path(&[pt(lo.x - 10. * s, y), pt(lo.x - s, y)], None, DIM, 0.155)
        }
        for x in [lo.x, hi.x] {
            d.path(&[pt(x, hi.y + s), pt(x, base + s)], None, DIM, 0.155)
        }
        let mut last = f64::INFINITY;
        let mut floors: Vec<_> = levels(p, info.level, info.all)
            .map(|l| l.elevation)
            .collect();
        floors.sort_by(f64::total_cmp);
        for z in floors {
            let y = if info.all { -z } else { 0. };
            if (last - y).abs() < 5. * s {
                continue;
            }
            last = y;
            let at = pt(hi.x + s * 1.6, y);
            d.path(
                &[at, at + pt(2. * s, -1.47 * s), at + pt(2. * s, 0.)],
                Some(INK),
                INK,
                0.112,
            );
            d.path(&[at, at + pt(14. * s, 0.)], None, INK, 0.159);
            let mut label = length_text(z.abs(), p.imperial);
            label.insert(0, if z < 0. { '−' } else { '+' });
            d.label(d.point(at) + pt(8., -2.141), label, 2.48)
        }
        Ok(())
    }
}
impl Paper {
    pub const SCALES: [u32; 16] = [
        5, 10, 20, 25, 40, 50, 75, 100, 150, 200, 250, 500, 750, 1000, 2000, 5000,
    ];

    /// Find a single conventional denominator for every requested page.
    /// Vertical extents come from the meshes, including eaves and flying
    /// stair guards that extend beyond the footprint of their owner.
    pub fn fit_scale(self, p: &Project, idx: usize, all: bool) -> Result<f64> {
        let visible = p.for_display();
        let p = visible.as_ref();
        let available = self.available();
        if available.min_element() <= 0. {
            return Err("Use a larger sheet.".into());
        }
        let mut scene = None;
        let mut required = 1_f64;
        for n in 0..self.pages(p, all) {
            let info = self.info(p, idx, all, n)?;
            let (lo, hi) = if info.view == SheetView::Plan {
                plan_bounds(p, info.level, all && info.book)
            } else {
                let scene = scene.get_or_insert_with(|| {
                    if all {
                        scene::Scene::all_levels(p)
                    } else {
                        scene::Scene::build(p, idx)
                    }
                });
                let frame = Frame::new(p, idx, self, info);
                let vertices = scene
                    .parts
                    .iter()
                    .flat_map(|part| &part.vertices)
                    .map(|v| frame.transform(v.position).truncate());
                let (mut lo, mut hi) =
                    bounds(vertices).ok_or("Show some walls or furniture first.")?;
                for l in levels(p, idx, all) {
                    let y = if all { -l.elevation } else { 0. };
                    lo.y = lo.y.min(y);
                    hi.y = hi.y.max(y)
                }
                (lo, hi)
            };
            required = required.max(((hi - lo) / available).max_element());
        }
        Self::SCALES
            .into_iter()
            .map(f64::from)
            .find(|n| *n >= required)
            .ok_or_else(|| "Use a larger sheet or fewer floors.".to_owned())
    }
}

use super::*;

/// Distance along the centreline, then left/right top heights. A doorway removes
/// the entire bottom interval. A window leaves a sill and a lintel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: [f64; 2],
}
pub fn wall_cells(w: &Wall) -> Vec<Cell> {
    let length = w.length();
    let mut cuts: Vec<_> = (0..=w.steps())
        .map(|i| length * i as f64 / w.steps() as f64)
        .collect();
    for o in &w.openings {
        let (a, b) = o.range();
        cuts.extend([a, b])
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.0001);
    let mut cells = vec![];
    for pair in cuts.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let center = (left + right) / 2.;
        let mut bottom = 0.;
        if let Some(o) = w
            .openings
            .iter()
            .find(|o| (center - o.offset).abs() < o.width / 2.)
        {
            if o.sill > 0. {
                cells.push(Cell {
                    left,
                    right,
                    bottom,
                    top: [o.sill; 2],
                })
            }
            bottom = o.height + o.sill;
        }
        let top = [w.height_at(left), w.height_at(right)];
        if top[0] > bottom || top[1] > bottom {
            cells.push(Cell {
                left,
                right,
                bottom,
                top,
            })
        }
    }
    cells
}
fn outward(w: &Wall, l: &Level) -> Role {
    let normal = (w.b - w.a).normalize_or_zero().perp();
    let mut pos = false;
    let mut neg = false;
    for r in &l.rooms {
        if !r.boundary.contains(&w.id) {
            continue;
        }
        if w.room_side(r) == WallSide::Right {
            pos = true
        } else {
            neg = true
        }
    }
    match (pos, neg) {
        (true, false) => Role::Exterior(-normal.as_vec2()),
        (false, true) => Role::Exterior(normal.as_vec2()),
        _ => Role::Solid,
    }
}
pub(super) fn wall(s: &mut Scene, w: &Wall, l: &Level) {
    let role = outward(w, l);
    let mut body = Part::new(w.id, &w.surface);
    body.role = role;
    let side_part = |surface: &Surface| {
        let mut p = Part::new(w.id, surface);
        p.role = role;
        p
    };
    let mut left = w.left.as_ref().map(side_part);
    let mut right = w.right.as_ref().map(side_part);
    let mut trim = Part::new(w.id, &Surface::new(PLASTER, Finish::Matte));
    trim.role = role;
    let half = w.thickness * 0.5;
    for cell in wall_cells(w) {
        let mut a = w.point(cell.left);
        let mut b = w.point(cell.right);
        let unit = (b - a).normalize_or_zero();
        let normal = unit.perp();
        let k = if w.arc == 0. {
            0.
        } else {
            half * (w.arc.to_radians().abs() / w.steps() as f64 * 0.5).tan()
        };
        if cell.left < 0.01 {
            a -= unit * half
        } else {
            a -= unit * k
        }
        if cell.right > w.length() - 0.01 {
            b += unit * half
        } else {
            b += unit * k
        }
        let n = normal * half;
        let [h1, h2] = cell.top;
        let q = [
            xyz(a - n, cell.bottom),
            xyz(b - n, cell.bottom),
            xyz(b + n, cell.bottom),
            xyz(a + n, cell.bottom),
            xyz(a - n, h1),
            xyz(b - n, h2),
            xyz(b + n, h2),
            xyz(a + n, h1),
        ];
        let mut builder = Builder::new(&mut body, Vec3::ZERO, 0.);
        // Leave the cap, underside and jambs on the base material. Long
        // faces use distance along the arc for continuous texture coordinates.
        for face in [[0, 1, 2, 3], [4, 7, 6, 5], [1, 5, 6, 2], [3, 7, 4, 0]] {
            builder.quad(face.map(|i| q[i]), w.surface.color);
        }
        let start = (cell.left - a.distance(w.point(cell.left))) as f32 * 0.001;
        let end = (cell.right + b.distance(w.point(cell.right))) as f32 * 0.001;
        for (face, side) in [([0, 4, 5, 1], &mut left), ([2, 6, 7, 3], &mut right)] {
            let part = side.as_mut().unwrap_or(&mut body);
            let tint = part.surface.color;
            let mut wall = Builder::new(part, Vec3::ZERO, 0.);
            let [v0, v1, v2, v3] = face.map(|i| q[i]);
            let normal = (v1 - v0).cross(v2 - v0).normalize_or_zero();
            if normal == Vec3::ZERO {
                continue;
            }
            let [t0, t1, t2, t3] = face.map(|i| {
                vec2(
                    if matches!(i, 0 | 3 | 4 | 7) {
                        start
                    } else {
                        end
                    },
                    -q[i].y,
                )
            });
            wall.tri_uv([v0, v1, v2], normal, tint, [t0, t1, t2]);
            wall.tri_uv([v0, v2, v3], normal, tint, [t0, t2, t3]);
        }
        if cell.bottom == 0. {
            let mut rail = Builder::new(&mut trim, xyz((a + b) * 0.5, 42.), unit.to_angle() as f32);
            for side in [-1., 1.] {
                rail.block(
                    vec3(0., 0., side * (half as f32 * 0.001 + 0.006)),
                    vec3(a.distance(b) as f32 * 0.001, 0.084, 0.013),
                    [217, 214, 203],
                );
            }
        }
    }
    s.parts.extend(
        [Some(body), Some(trim), left, right]
            .into_iter()
            .flatten()
            .filter(|part| !part.vertices.is_empty()),
    );
    for o in &w.openings {
        let mut frame = Part::new(o.id, &Surface::new(PLASTER, Finish::Matte));
        frame.role = role;
        let mut glass = Part::new(o.id, &Surface::new([173, 209, 221], Finish::Gloss));
        glass.role = Role::Glass(role.exterior());
        let (left, right) = o.range();
        let a = w.point(left);
        let b = w.point(right);
        let angle = (b - a).to_angle() as f32;
        let center = xyz((a + b) * 0.5, o.sill);
        let mut f = Builder::new(&mut frame, center, angle);
        let width = (a.distance(b) * 0.001) as f32;
        let h = (o.height * 0.001) as f32;
        let depth = w.thickness as f32 * 0.001;
        let trim = if o.kind == OpeningKind::Window {
            [72, 81, 83]
        } else {
            [191, 157, 117]
        };
        let edge = 0.042_f32.min(width * 0.1).min(h * 0.1);
        for sign in [-1., 1.] {
            f.block(
                vec3(sign * (width - edge) / 2., h / 2., 0.),
                vec3(edge, h, depth + 0.018),
                trim,
            )
        }
        f.block(
            vec3(0., h - edge / 2., 0.),
            vec3(width, edge, depth + 0.018),
            trim,
        );
        if o.kind == OpeningKind::Window {
            f.block(
                vec3(0., edge / 2., 0.),
                vec3(width + 0.07, edge, depth + 0.12),
                [227, 216, 198],
            );
            if width > 0.85 {
                f.block(vec3(0., h / 2., 0.), vec3(edge, h, 0.052), trim)
            }
            let mut g = Builder::new(&mut glass, center, angle);
            g.block(
                vec3(0., h / 2., 0.),
                vec3(width - edge * 2., h - edge * 2., 0.008),
                [167, 205, 220],
            );
            s.parts.push(glass)
        } else {
            f.block(
                Vec3::Y * 0.002,
                vec3(width, 0.006, depth + 0.02),
                [178, 138, 94],
            );
            if o.kind == OpeningKind::Door {
                let sign = if o.flip { -1. } else { 1. };
                let x = -width / 2. + edge + 0.018;
                let z = sign * (width / 2. - edge);
                f.block(
                    vec3(x, h / 2., z),
                    vec3(0.038, h - edge * 1.1, width - edge * 2.),
                    [188, 146, 101],
                );
                f.block(
                    vec3(x, h * 0.48, z * 1.8),
                    vec3(0.133, 0.032, 0.07),
                    [77, 70, 60],
                );
            }
        }
        s.parts.push(frame)
    }
}
pub(super) fn floor(scene: &mut Scene, r: &Room, l: &Level, links: &[Stairway]) {
    let (a, b) = bounds(r.points.iter().copied()).unwrap();
    let height = l
        .walls
        .iter()
        .filter(|w| r.boundary.contains(&w.id))
        .map(|w| w.height)
        .reduce(f64::max)
        .unwrap_or(HEIGHT);
    for is_top in [false, true] {
        let surface = if is_top {
            let Some(s) = &r.ceiling else { continue };
            s
        } else {
            &r.surface
        };
        let mut points = r.points.clone();
        let mut holes = vec![];
        let mut part = Part::new(r.id, surface);
        if is_top {
            part.role = Role::Ceiling
        }
        let mut builder = Builder::new(&mut part, Vec3::ZERO, 0.);
        let mut edge = |outline: &[Point]| {
            if !is_top {
                for (x, y) in edges(outline) {
                    builder.quad(
                        [xyz(x, -100.), xyz(x, 0.), xyz(y, 0.), xyz(y, -100.)],
                        shade(surface.color, 0.8),
                    );
                }
            }
        };
        edge(&r.points);
        for stair in links.iter().filter(|s| {
            if is_top {
                s.bottom_room == r.id
            } else {
                s.top_room == r.id
            }
        }) {
            holes.push(points.len());
            points.extend(stair.corners);
            edge(&stair.corners)
        }
        let flat: Vec<_> = points.iter().flat_map(|p| p.to_array()).collect();
        let Ok(index) = earcutr::earcut(&flat, &holes, 2) else {
            scene
                .warnings
                .push(format!("Could not triangulate {}", r.name));
            continue;
        };
        for tri in index.chunks_exact(3) {
            let [u, mut v, mut w] = [0, 1, 2].map(|i| points[tri[i]]);
            if (v - u).perp_dot(w - u) > 0. {
                std::mem::swap(&mut v, &mut w)
            }
            if is_top {
                let t = |p: Point| xyz(p, height + r.slope * (p.x - a.x) / (b.x - a.x).max(1.));
                builder.tri(t(u), t(w), t(v), surface.color)
            } else {
                builder.tri(xyz(u, 0.), xyz(v, 0.), xyz(w, 0.), surface.color);
                builder.tri(
                    xyz(u, -100.),
                    xyz(w, -100.),
                    xyz(v, -100.),
                    shade(surface.color, 0.78),
                );
            }
        }
        scene.parts.push(part);
    }
}

/// A guard around the three closed edges of a connected upper landing.
/// The fourth side is the exit at local -Z. It stays clear for the walker.
pub(super) fn guard(scene: &mut Scene, flight: &Stairway, stair: &Item) {
    let wood = shade(stair.surface.color, 0.78);
    let metal = [48, 53, 53];
    let mut part = Part::new(flight.top_room, &Surface::new(wood, Finish::Matte));
    let mut guard = Builder::new(
        &mut part,
        xyz(stair.pos, 0.),
        stair.angle.to_radians() as f32,
    );
    let x = stair.width as f32 * 0.0005 + 0.03;
    let z = stair.depth as f32 * 0.0005 + 0.03;
    let corners = [
        vec3(-x, 0., -z),
        vec3(-x, 0., z),
        vec3(x, 0., z),
        vec3(x, 0., -z),
    ];
    let height = Vec3::Y * 0.96;
    for corner in corners {
        guard.rod(corner, corner + height, 0.021, metal);
        guard.drum(corner + height, Vec2::splat(0.06), 0.05, 1., 8, wood);
    }
    for [a, b] in [[0, 1], [1, 2], [2, 3]] {
        let (start, end) = (corners[a], corners[b]);
        guard.rod(start + height, end + height, 0.028, wood);
        let count = (start.distance(end) / 0.15).ceil().clamp(2., 64.) as i32;
        for i in 1..count {
            let p = start.lerp(end, i as f32 / count as f32);
            guard.rod(p, p + height, 0.009, metal);
        }
    }
    scene.parts.push(part);
}

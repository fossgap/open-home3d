use super::*;

/// Distance along the centreline, then left/right top heights. A doorway removes
/// the entire bottom interval. A window leaves a sill and a lintel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub end_bottom: f64,
    pub top: [f64; 2],
}
pub fn wall_cells(w: &Wall) -> Vec<Cell> {
    cells(w, std::iter::empty())
}
fn cells(w: &Wall, boundaries: impl Iterator<Item = f64>) -> Vec<Cell> {
    let length = w.length();
    let mut cuts: Vec<_> = (0..=w.steps())
        .map(|i| length * i as f64 / w.steps() as f64)
        .collect();
    cuts.extend(boundaries);
    let mut holes: Vec<_> = w
        .openings
        .iter()
        .map(|o| {
            let (a, b) = o.range();
            let profile = o.outline();
            cuts.extend([a, b]);
            cuts.extend(profile.iter().map(|p| p.x));
            (o, profile)
        })
        .collect();
    // In a given strip, disjoint openings can occur at several heights.
    holes.sort_by(|(a, _), (b, _)| a.sill.total_cmp(&b.sill));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.0001);
    let mut cells = vec![];
    for pair in cuts.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let center = (left + right) * 0.5;
        let mut bottom = [0.; 2];
        let mut fill = |lo: [f64; 2], top: [f64; 2]| {
            if top[0] > lo[0] + 1e-6 || top[1] > lo[1] + 1e-6 {
                cells.push(Cell {
                    left,
                    right,
                    bottom: lo[0],
                    end_bottom: lo[1],
                    top,
                });
            }
        };
        for (o, profile) in holes
            .iter()
            .filter(|(o, _)| (center - o.offset).abs() < o.width * 0.5)
        {
            if profile.is_empty() {
                fill(bottom, [o.sill; 2]);
                bottom = [o.height + o.sill; 2];
            } else {
                for cut in crate::cutout::bands(profile, left, right).chunks_exact(2) {
                    fill(bottom, cut[0]);
                    bottom = cut[1];
                }
            }
        }
        fill(bottom, [w.height_at(left), w.height_at(right)]);
    }
    cells
}
/// End caps, curve mitres and thickness are shared with printed sections.
pub(crate) fn wall_span(w: &Wall, cell: &mut Cell) -> (Point, Point, Point) {
    let half = w.thickness * 0.5;
    let mut a = w.point(cell.left);
    let mut b = w.point(cell.right);
    let unit = (b - a).normalize_or_zero();
    let normal = unit.perp();
    let k = if w.arc == 0. {
        0.
    } else {
        half * (w.arc.to_radians().abs() * (cell.right - cell.left) / w.length() * 0.5).tan()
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
    // Centreline heights are measured at the two handles. Extending a
    // sloped wall for its end caps must not change its pitch or move the
    // roof line at those handles. Sills keep their own opening profiles.
    if w.height != w.end_height && cell.top == [w.height_at(cell.left), w.height_at(cell.right)] {
        let slope = (w.end_height - w.height) / w.length();
        cell.top[0] = (cell.top[0] - a.distance(w.point(cell.left)) * slope).max(cell.bottom);
        cell.top[1] = (cell.top[1] + b.distance(w.point(cell.right)) * slope).max(cell.end_bottom);
    }
    let n = normal * half;
    (a, b, n)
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
pub(super) fn wall(s: &mut Scene, w: &Wall, l: &Level, runs: &[WallRun]) {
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
    let sides = [WallSide::Left, WallSide::Right];
    let mut boards = sides.map(|side| {
        w.baseboards
            .side(side)
            .map(|b| side_part(b.surface.as_ref().unwrap_or_else(|| w.face(side))))
    });
    let mut painted = runs
        .iter()
        .filter_map(|run| {
            let surface = l.room(run.room?)?.wall_finishes.get(&w.id)?;
            Some((run, side_part(surface)))
        })
        .collect::<Vec<_>>();
    let cuts = painted.iter().flat_map(|(r, _)| [r.from, r.to]);
    let parts = if s.cuts.affected(w.id) {
        s.cuts.split(w, cuts)
    } else {
        cells(w, cuts)
    };
    for mut cell in parts {
        for (side, dest) in sides.into_iter().zip(&mut boards) {
            if let (Some(board), Some(part)) = (w.baseboards.side(side), dest.as_mut()) {
                for piece in board.sections(cell) {
                    cladding(part, w, side, board, piece);
                }
            }
        }
        let (a, b, n) = wall_span(w, &mut cell);
        let [h1, h2] = cell.top;
        let q = [
            xyz(a - n, cell.bottom),
            xyz(b - n, cell.end_bottom),
            xyz(b + n, cell.end_bottom),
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
        let mid = (cell.left + cell.right) * 0.5;
        for (face, side, base) in [
            ([0, 4, 5, 1], WallSide::Left, &mut left),
            ([2, 6, 7, 3], WallSide::Right, &mut right),
        ] {
            let part = painted
                .iter_mut()
                .find(|(r, _)| r.side == side && mid >= r.from && mid < r.to)
                .map(|(_, p)| p)
                .or(base.as_mut())
                .unwrap_or(&mut body);
            let tint = part.surface.color;
            let mut wall = Builder::new(part, Vec3::ZERO, 0.);
            let [v0, v1, v2, v3] = face.map(|i| q[i]);
            let n1 = (v1 - v0).cross(v2 - v0);
            let n2 = (v2 - v0).cross(v3 - v0);
            let normal = (n1 + n2).normalize_or_zero();
            if normal == Vec3::ZERO {
                continue;
            }
            let [t0, t1, t2, t3] = face.map(|i| {
                vec2(
                    (if matches!(i, 0 | 3 | 4 | 7) {
                        start
                    } else {
                        end
                    }) * w.face_scale(side) as f32,
                    -q[i].y,
                )
            });
            if n1 != Vec3::ZERO {
                wall.tri_uv([v0, v1, v2], normal, tint, [t0, t1, t2]);
            }
            if n2 != Vec3::ZERO {
                wall.tri_uv([v0, v2, v3], normal, tint, [t0, t2, t3]);
            }
        }
    }
    let [mut left_trim, mut right_trim] = boards;
    if let (Some(left), Some(right)) = (&mut left_trim, &mut right_trim)
        && left.surface == right.surface
    {
        left.vertices.append(&mut right.vertices);
    }
    s.parts.extend(
        [Some(body), left_trim, right_trim, left, right]
            .into_iter()
            .flatten()
            .chain(painted.into_iter().map(|(_, p)| p))
            .filter(|part| !part.vertices.is_empty()),
    );
    for o in &w.openings {
        frames::opening(s, w, o, role);
    }
}
pub(super) fn floor(scene: &mut Scene, r: &Room, l: &Level, links: &[Stairway]) {
    let ceiling = r.ceiling_line(l);
    for is_top in [false, true] {
        let surface = if is_top {
            let Some(s) = &r.ceiling else { continue };
            s
        } else if r.floor_hidden {
            continue;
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
        for ring in &r.voids {
            holes.push(points.len());
            points.extend_from_slice(ring);
            edge(ring);
        }
        for stair in links.iter().filter(|s| {
            if is_top {
                s.bottom_room == r.id
            } else {
                s.top_room == r.id
            }
        }) {
            holes.push(points.len());
            points.extend_from_slice(&stair.outline);
            edge(&stair.outline)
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
                let t = |p: Point| xyz(p, ceiling(p));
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

/// Build the visible face, caps and reveals from the same clipped cell used
/// by the linear takeoff. The back is flush against the solid wall.
fn cladding(part: &mut Part, w: &Wall, side: WallSide, board: &Baseboard, mut c: Cell) {
    let (a, b, mut n) = wall_span(w, &mut c);
    if side == WallSide::Left {
        n = -n;
    }
    let thickness = n.normalize_or_zero() * board.thickness;
    let base = [
        (a + n, c.bottom),
        (a + n, c.top[0]),
        (b + n, c.top[1]),
        (b + n, c.end_bottom),
    ];
    let front = base.map(|(at, y)| xyz(at + thickness, y));
    let inside = base.map(|(at, y)| xyz(at, y));
    let u = [
        c.left - a.distance(w.point(c.left)),
        c.right + b.distance(w.point(c.right)),
    ]
    .map(|x| (x * w.face_scale(side) * 0.001) as f32);
    let uv = [0, 1, 2, 3].map(|i| vec2(u[i / 2], -front[i].y));
    let mut builder = Builder::new(part, Vec3::ZERO, 0.);
    let paint = builder.part.surface.color;
    for mut face in [[0, 1, 2], [0, 2, 3]] {
        if side == WallSide::Right {
            face.swap(1, 2);
        }
        let [a, b, c] = face.map(|i| front[i]);
        if let Some(normal) = (b - a).cross(c - a).try_normalize() {
            builder.tri_uv([a, b, c], normal, paint, face.map(|i| uv[i]));
        }
    }
    for i in 0..4 {
        let j = (i + 1) % 4;
        let mut points = [front[j], front[i], inside[i], inside[j]];
        if side == WallSide::Right {
            points.reverse();
        }
        builder.quad(points, paint);
    }
}

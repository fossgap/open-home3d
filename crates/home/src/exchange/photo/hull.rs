//! Intersect registered orthographic silhouettes. One bit per x voxel
//! makes it possible to find exposed faces without producing internal boxes.
use super::{Capture, ModelVertex};
use glam::{Vec3, vec3};

const MAX_QUADS: usize = 16_384;
const PIVOT: Vec3 = vec3(0.5, 0., 0.5);

fn corner(axis: usize, plane: usize, a: usize, b: usize) -> [usize; 3] {
    match axis {
        0 => [plane, b, a],
        1 => [a, plane, b],
        _ => [a, b, plane],
    }
}
fn index([x, y, z]: [usize; 3], n: usize) -> usize {
    (y * (n + 1) + z) * (n + 1) + x
}

/// A vertex at the centre of the sign-changing edges in each dual cell
/// replaces the right-angle steps of a voxel surface. Relax the net twice
/// while keeping every vertex in its own cell, including thin walls.
struct Net {
    points: Vec<Vec3>,
}
impl Net {
    fn new(shell: &Shell) -> Option<Self> {
        let n = shell.n;
        let mut faces = Vec::new();
        for (axis, grid) in shell.sides.iter().enumerate() {
            for (i, pair) in grid.iter().enumerate() {
                let (plane, b) = (i / n, i % n);
                let mut row = pair[0] | pair[1];
                while row != 0 {
                    if faces.len() >= MAX_QUADS {
                        return None;
                    }
                    let a = row.trailing_zeros() as usize;
                    faces.push(
                        [[a, b], [a + 1, b], [a + 1, b + 1], [a, b + 1]]
                            .map(|[a, b]| index(corner(axis, plane, a, b), n)),
                    );
                    row &= row - 1;
                }
            }
        }
        let count = (n + 1).pow(3);
        let point = |i: usize| {
            let part = i / (n + 1);
            vec3(
                (i % (n + 1)) as f32,
                (part / (n + 1)) as f32,
                (part % (n + 1)) as f32,
            )
        };
        let mut points: Vec<_> = (0..count).map(point).collect();
        let limit = Vec3::splat(0.47);
        for _ in 0..3 {
            let mut next = vec![Vec3::ZERO; count];
            let mut degree = vec![0u8; count];
            for face in &faces {
                let center = face.iter().map(|&i| points[i]).sum::<Vec3>() * 0.25;
                for &i in face {
                    next[i] += center;
                    degree[i] += 1;
                }
            }
            for (i, &w) in degree.iter().enumerate() {
                if w > 0 {
                    let origin = point(i);
                    points[i] = (next[i] / w as f32).clamp(origin - limit, origin + limit);
                }
            }
        }
        Some(Self { points })
    }
}
struct Shell {
    n: usize,
    // At every plane, a 2D bit mask for each normal direction.
    sides: [Vec<[u128; 2]>; 3],
}
impl Shell {
    fn new(photos: &Capture, n: usize) -> Self {
        let [front, side, top] = photos.rasters(n);
        let mut volume = vec![0u128; n * n];
        for y in 0..n {
            for z in 0..n {
                if side.bits[n - 1 - y] & (1 << (n - 1 - z)) != 0 {
                    volume[y * n + z] = front.bits[n - 1 - y] & top.bits[z];
                }
            }
        }
        for field in &photos.depths {
            field.carve(n, &mut volume);
        }
        let span = |z: usize, y: usize| if z < n && y < n { volume[y * n + z] } else { 0 };
        let mut sides: [Vec<[u128; 2]>; 3] = std::array::from_fn(|_| vec![[0, 0]; (n + 1) * n]);
        for y in 0..n {
            for z in 0..n {
                let row = span(z, y);
                if row == 0 {
                    continue;
                }
                sides[2][z * n + y][0] = row & !span(z.wrapping_sub(1), y);
                sides[2][(z + 1) * n + y][1] = row & !span(z + 1, y);
                sides[1][y * n + z][0] = row & !span(z, y.wrapping_sub(1));
                sides[1][(y + 1) * n + z][1] = row & !span(z, y + 1);
                // Only end bits on each run contribute an X face.
                for (dir, mut ends) in [row & !(row << 1), row & !(row >> 1)]
                    .into_iter()
                    .enumerate()
                {
                    while ends != 0 {
                        let x = ends.trailing_zeros() as usize;
                        sides[0][(x + dir) * n + y][dir] |= 1 << z;
                        ends &= ends - 1;
                    }
                }
            }
        }
        Self { n, sides }
    }
    fn mesh(self, photos: &Capture) -> Option<Vec<ModelVertex>> {
        let mut vertices = vec![];
        let n = self.n;
        let net = if photos.smooth {
            Some(Net::new(&self)?)
        } else {
            None
        };
        for (axis, mut grid) in self.sides.into_iter().enumerate() {
            for (plane, rows) in grid.chunks_exact_mut(n).enumerate() {
                for dir in [0, 1] {
                    for v in 0..n {
                        while rows[v][dir] != 0 {
                            if vertices.len() >= MAX_QUADS * 6 {
                                return None;
                            }
                            let u = rows[v][dir].trailing_zeros() as usize;
                            let width = if net.is_some() {
                                1
                            } else {
                                (rows[v][dir] >> u).trailing_ones() as usize
                            };
                            let strip = ((1u128 << width) - 1) << u;
                            let mut end = v;
                            while end < n && rows[end][dir] & strip == strip {
                                rows[end][dir] &= !strip;
                                end += 1;
                                if net.is_some() {
                                    break;
                                }
                            }
                            let points = [[u, v], [u + width, v], [u + width, end], [u, end]].map(
                                |[a, b]| {
                                    let xyz = corner(axis, plane, a, b);
                                    let pos = if let Some(net) = &net {
                                        net.points[index(xyz, n)]
                                    } else {
                                        Vec3::from_array(xyz.map(|p| p as f32))
                                    };
                                    pos / n as f32
                                },
                            );
                            let quad = points.map(|point| ModelVertex {
                                point,
                                normal: Vec3::ZERO,
                                emission: Vec3::ZERO,
                                color: [255; 3],
                                glass: false,
                                hinge: 0,
                                hidden: false,
                                diffuser: false,
                                optics: None,
                                uv: Some(photos.uv(axis, point, dir > 0, n)),
                            });
                            let normal = (points[1] - points[0]).cross(points[2] - points[0]);
                            let order = if (normal[axis] > 0.) == (dir > 0) {
                                [0, 1, 2, 0, 2, 3]
                            } else {
                                [0, 2, 1, 0, 3, 2]
                            };
                            vertices.extend(order.map(|k| quad[k]));
                        }
                    }
                }
            }
        }
        // Inconsistent outlines can trim the occupied bounds. Keep the
        // physical dimensions exact and keep the original UV projection.
        if !vertices.is_empty() {
            let lo = vertices.iter().map(|v| v.point).reduce(Vec3::min)?;
            let hi = vertices.iter().map(|v| v.point).reduce(Vec3::max)?;
            for v in &mut vertices {
                v.point = (v.point - lo) / (hi - lo) - PIVOT;
            }
        }
        Some(vertices)
    }
}
pub(super) fn model(photos: &Capture) -> crate::Result<Vec<ModelVertex>> {
    let sizes: &[usize] = if photos.smooth {
        &[72, 56, 48, 40, 32, 24, 16]
    } else {
        &[96, 64, 40, 24, 16]
    };
    for &n in sizes {
        if let Some(vertices) = Shell::new(photos, n).mesh(photos)
            && !vertices.is_empty()
        {
            return Ok(vertices);
        }
    }
    Err(
        "The silhouettes do not overlap. Correct the outlines or reverse the side or top photo."
            .into(),
    )
}

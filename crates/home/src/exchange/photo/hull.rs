//! Intersect registered orthographic silhouettes. One bit per x voxel
//! makes it possible to find exposed faces without producing internal boxes.
use super::{Capture, ModelVertex, Raster};
use glam::{Vec3, vec3};

const MAX_QUADS: usize = 16_384;
const PIVOT: Vec3 = vec3(0.5, 0., 0.5);

struct Shell {
    n: usize,
    // At every plane, a 2D bit mask for each normal direction.
    sides: [Vec<[u128; 2]>; 3],
}
impl Shell {
    fn new([front, side, top]: &[Raster; 3], n: usize) -> Self {
        let span = |x: usize, y: usize| {
            if x < n && y < n && side.bits[n - 1 - y] & (1 << (n - 1 - x)) != 0 {
                front.bits[n - 1 - y] & top.bits[x]
            } else {
                0
            }
        };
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
        for (axis, mut grid) in self.sides.into_iter().enumerate() {
            for (plane, rows) in grid.chunks_exact_mut(n).enumerate() {
                for dir in [0, 1] {
                    for v in 0..n {
                        while rows[v][dir] != 0 {
                            if vertices.len() >= MAX_QUADS * 6 {
                                return None;
                            }
                            let u = rows[v][dir].trailing_zeros() as usize;
                            let width = (rows[v][dir] >> u).trailing_ones() as usize;
                            let strip = ((1u128 << width) - 1) << u;
                            let mut end = v;
                            while end < n && rows[end][dir] & strip == strip {
                                rows[end][dir] &= !strip;
                                end += 1;
                            }
                            let points = [[u, v], [u + width, v], [u + width, end], [u, end]].map(
                                |[a, b]| {
                                    let xyz = match axis {
                                        0 => [plane, b, a],
                                        1 => [a, plane, b],
                                        _ => [a, b, plane],
                                    };
                                    Vec3::from_array(xyz.map(|p| p as f32 / n as f32))
                                },
                            );
                            let quad = points.map(|point| ModelVertex {
                                point,
                                color: [255; 3],
                                glass: false,
                                hinge: 0,
                                uv: Some(photos.uv(axis, point)),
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
    for n in [96, 64, 40, 24, 16] {
        let pictures = photos.rasters(n);
        if let Some(vertices) = Shell::new(&pictures, n).mesh(photos)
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

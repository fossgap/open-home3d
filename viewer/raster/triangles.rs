use super::*;

/// The offline GLB uses a 36-byte, little-endian interleaved layout.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Vertex {
    pub p: V,
    pub normal: V,
    pub color: [u8; 4],
    pub uv: [f32; 2],
}
const _: () = assert!(std::mem::size_of::<Vertex>() == 36);

#[derive(Default, Clone, Copy)]
pub(super) struct Hit {
    pub z: f32,
    pub first: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Default, Clone, Copy)]
struct Point {
    p: V,
    u: f32,
    v: f32,
}
const NEAR: f32 = 0.025;
impl Point {
    fn intersect(self, b: Self) -> Self {
        let t = (NEAR - self.p[2]) / (b.p[2] - self.p[2]);
        let mut p = add(self.p, scaled(sub(b.p, self.p), t));
        p[2] = NEAR;
        Self {
            p,
            u: self.u + (b.u - self.u) * t,
            v: self.v + (b.v - self.v) * t,
        }
    }
    fn project(self, w: f32, h: f32, f: f32) -> Self {
        let z = 1. / self.p[2];
        Self {
            p: [w + self.p[0] * z * f, h - self.p[1] * z * f, z],
            u: self.u * z,
            v: self.v * z,
        }
    }
}

/// Iterate covered pixel centres. Both the depth map and the main pass
/// interpolate a depth increasing towards the observer.
#[inline]
fn scan(w: usize, h: usize, a: V, b: V, c: V, mut cover: impl FnMut(usize, f32, f32, f32)) {
    let [x, y, z] = a;
    let x0 = x.min(b[0]).min(c[0]).floor() as usize;
    let y0 = y.min(b[1]).min(c[1]).floor() as usize;
    let x1 = (x.max(b[0]).max(c[0]).ceil() as usize).min(w);
    let y1 = (y.max(b[1]).max(c[1]).ceil() as usize).min(h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let [ux, uy, uz] = sub(b, a);
    let [vx, vy, vz] = sub(c, a);
    let det = ux * vy - uy * vx;
    if det.abs() < 0.0001 {
        return;
    }
    let inv = det.recip();
    for row in y0..y1 {
        let dy = row as f32 + 0.5 - y;
        for col in x0..x1 {
            let dx = col as f32 + 0.5 - x;
            let u = (dx * vy - dy * vx) * inv;
            let v = (dy * ux - dx * uy) * inv;
            if u >= -1e-6 && v >= -1e-6 && u + v <= 1.000001 {
                cover(row * w + col, z + u * uz + v * vz, u, v);
            }
        }
    }
}

impl Buffer {
    #[inline]
    fn raster(&mut self, a: Point, b: Point, c: Point, first: usize, glass: bool) {
        scan(self.w, self.h, a.p, b.p, c.p, |idx, z, u, v| {
            let pixel = &mut self.hit[idx];
            if pixel.z >= z {
                return;
            }
            if glass {
                self.glass[idx] = (first + 1) as u32;
                return;
            }
            *pixel = Hit {
                z,
                first: first as u32,
                u: (a.u + u * (b.u - a.u) + v * (c.u - a.u)) / z,
                v: (a.v + u * (b.v - a.v) + v * (c.v - a.v)) / z,
            };
        });
    }
    pub fn draw(&mut self, camera: Camera, vertices: &[Vertex], start: usize, glass: bool) {
        let half_w = self.w as f32 * 0.5;
        let half_h = self.h as f32 * 0.5;
        let f = half_h / camera.angle;
        let project = |p: Point| p.project(half_w, half_h, f);
        for (tri, v) in vertices.chunks_exact(3).enumerate() {
            let first = start + tri * 3;
            let points = [0, 1, 2].map(|i| {
                let p = sub(v[i].p, camera.eye);
                Point {
                    p: [
                        dot(p, camera.right),
                        dot(p, camera.up),
                        dot(p, camera.forward),
                    ],
                    u: if i == 1 { 1. } else { 0. },
                    v: if i == 2 { 1. } else { 0. },
                }
            });
            if points.iter().all(|p| p.p[2] < NEAR) {
                continue;
            }
            if points.iter().all(|p| p.p[2] >= NEAR) {
                let [a, b, c] = points.map(project);
                self.raster(a, b, c, first, glass);
                continue;
            }
            // Clip attributes before the perspective divide. A triangle
            // crossing the eye plane becomes either a triangle or a quad.
            let mut poly = [Point::default(); 4];
            let mut count = 0;
            for k in 0..3 {
                let (a, b) = (points[k], points[(k + 1) % 3]);
                if a.p[2] >= NEAR {
                    poly[count] = project(a);
                    count += 1;
                }
                if (a.p[2] >= NEAR) != (b.p[2] >= NEAR) {
                    poly[count] = project(a.intersect(b));
                    count += 1;
                }
            }
            for i in 2..count {
                self.raster(poly[0], poly[i - 1], poly[i], first, glass)
            }
        }
    }
}

const SIDE: usize = 1024;
#[derive(Default)]
pub(super) struct Shadow {
    basis: [V; 3],
    center: V,
    span: f32,
    depth: Vec<f32>,
}
impl Shadow {
    #[inline]
    fn project(&self, p: V) -> V {
        let d = sub(p, self.center);
        [
            dot(d, self.basis[0]) + SIDE as f32 * 0.5,
            dot(d, self.basis[1]) + SIDE as f32 * 0.5,
            dot(d, self.basis[2]),
        ]
    }
    pub fn begin(&mut self, center: V, sun: V, span: f32) {
        self.span = span.max(0.01);
        self.center = center;
        let normal = if sun[1].abs() > 0.98 {
            [0., 0., 1.]
        } else {
            [0., 1., 0.]
        };
        let x = normalized(cross(sun, normal));
        let y = cross(x, sun);
        let k = SIDE as f32 * 0.5 / self.span;
        self.basis = [scaled(x, k), scaled(y, k), sun];
        self.depth.resize(SIDE * SIDE, 0.);
        self.depth.fill(f32::NEG_INFINITY);
    }
    pub fn cast(&mut self, vertices: &[Vertex]) {
        for v in vertices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| self.project(v[i].p));
            scan(SIDE, SIDE, a, b, c, |idx, z, _, _| {
                self.depth[idx] = self.depth[idx].max(z)
            })
        }
    }
    #[inline]
    pub fn visibility(&self, p: V) -> f32 {
        let [x, y, z] = self.project(p);
        if x < 1. || y < 1. || x >= SIDE as f32 - 1. || y >= SIDE as f32 - 1. {
            return 1.;
        }
        let lit = z + self.span * 0.001;
        let first = (y as usize - 1) * SIDE + x as usize - 1;
        let mut count = 0;
        for offset in [first, first + SIDE, first + SIDE * 2] {
            for d in &self.depth[offset..offset + 3] {
                count += u32::from(lit >= *d)
            }
        }
        count as f32 / 9.
    }
}

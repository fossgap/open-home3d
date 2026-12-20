use super::*;

/// A builder in local, metre-scale object coordinates. Every three vertices form one triangle.
pub(crate) struct Builder<'a> {
    pub part: &'a mut Part,
    pub center: Vec3,
    pub rotation: Mat3,
    pub distant: bool,
    pub diffuser: bool,
}
impl<'a> Builder<'a> {
    pub fn new(part: &'a mut Part, center: Vec3, yaw: f32) -> Self {
        Self {
            part,
            center,
            rotation: Mat3::from_rotation_y(-yaw),
            distant: false,
            diffuser: false,
        }
    }
    pub fn tri_uv(&mut self, pts: [Vec3; 3], n: Vec3, c: Paint, uv: [Vec2; 3]) {
        let n = self.rotation * n;
        for (v, t) in pts.into_iter().zip(uv) {
            self.part.vertices.push(Vertex {
                position: self.center + self.rotation * v,
                normal: n,
                color: c,
                diffuser: self.diffuser,
                uv: self.part.surface.texture_coords(t),
            })
        }
    }
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, paint: Paint) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let uv = [a, b, c].map(|p| {
            if n.y.abs() > 0.6 {
                vec2(p.x, p.z)
            } else if n.x.abs() > 0.6 {
                vec2(p.z, -p.y)
            } else {
                vec2(p.x, -p.y)
            }
        });
        self.tri_uv([a, b, c], n, paint, uv);
    }
    pub fn quad(&mut self, [a, b, c, d]: [Vec3; 4], paint: Paint) {
        self.tri(a, b, c, paint);
        self.tri(a, c, d, paint);
    }
    pub fn panel(&mut self, [a, b, c, d]: [Vec3; 4], paint: Paint) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        // A photograph fills the front by default. A physical texture
        // repeat instead starts at the top left and uses metres.
        let (u, v) = if self.part.surface.repeat.is_some() {
            (Vec2::X * a.distance(b), Vec2::Y * a.distance(d))
        } else {
            (Vec2::X, Vec2::Y)
        };
        self.tri_uv([a, b, c], n, paint, [v, u + v, u]);
        self.tri_uv([a, c, d], n, paint, [v, u, Vec2::ZERO]);
    }
    pub fn block(&mut self, at: Vec3, size: Vec3, c: Paint) {
        let [w, h, d] = (size * 0.5).to_array();
        let pts = [
            (-w, -h, -d),
            (w, -h, -d),
            (w, -h, d),
            (-w, -h, d),
            (-w, h, -d),
            (w, h, -d),
            (w, h, d),
            (-w, h, d),
        ]
        .map(|v| at + Vec3::from(v));
        self.prism(pts, c);
    }
    pub fn prism(&mut self, pts: [Vec3; 8], c: Paint) {
        for face in [
            [0, 1, 2, 3],
            [4, 7, 6, 5],
            [0, 4, 5, 1],
            [1, 5, 6, 2],
            [2, 6, 7, 3],
            [3, 7, 4, 0],
        ] {
            self.quad(face.map(|i| pts[i]), c)
        }
    }
    /// A rounded cuboid for upholstery and padded edges.
    pub fn soft(&mut self, at: Vec3, size: Vec3, r: f32, c: Paint) {
        if self.distant {
            return self.block(at, size, c);
        }
        // A 4x4 grid per face projects the edges onto the rounded box.
        // Sharing analytic normals across face seams keeps upholstery smooth
        // without subdividing the large flat regions.
        let half = size * 0.5;
        let r = r.min(size.min_element() * 0.42);
        let inner = half - Vec3::splat(r);
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            let stops = |k: usize| [-half[k], -inner[k], inner[k], half[k]];
            for sign in [-1., 1.] {
                let grid: [(Vec3, Vec3, Vec2); 16] = std::array::from_fn(|i| {
                    let mut p = Vec3::ZERO;
                    p[axis] = sign * half[axis];
                    p[u] = stops(u)[i % 4];
                    p[v] = sign * stops(v)[i / 4];
                    let core = p.clamp(-inner, inner);
                    let normal = (p - core).normalize_or_zero();
                    let point = at + core + normal * r;
                    (point, normal, vec2(point[u], point[v]))
                });
                for i in [0, 1, 2, 4, 5, 6, 8, 9, 10] {
                    for ids in [[i, i + 1, i + 5], [i, i + 5, i + 4]] {
                        let vertices = ids.map(|j| grid[j]);
                        self.tri_uv(
                            vertices.map(|v| v.0),
                            vertices[0].1,
                            c,
                            vertices.map(|v| v.2),
                        );
                        for (out, (_, n, _)) in self
                            .part
                            .vertices
                            .last_chunk_mut::<3>()
                            .unwrap()
                            .iter_mut()
                            .zip(vertices)
                        {
                            out.normal = self.rotation * n;
                        }
                    }
                }
            }
        }
    }
    /// Rotate a cushion around its own centre rather than the furniture pivot.
    pub fn cushion(&mut self, at: Vec3, size: Vec3, r: f32, c: Paint, tilt: f32, roll: f32) {
        let (origin, frame) = (self.center, self.rotation);
        self.center += frame * at;
        self.rotation = frame * Mat3::from_rotation_z(roll) * Mat3::from_rotation_x(tilt);
        self.soft(Vec3::ZERO, size, r, c);
        self.center = origin;
        self.rotation = frame;
    }
    pub fn drum(
        &mut self,
        at: Vec3,
        diameter: Vec2,
        height: f32,
        top: f32,
        sides: usize,
        c: Paint,
    ) {
        let sides = if self.distant { sides.min(8) } else { sides };
        let top_center = at + Vec3::Y * height * 0.5;
        let base = at - Vec3::Y * height * 0.5;
        let ring = |i: usize| {
            let t = std::f32::consts::TAU * i as f32 / sides as f32;
            vec3(t.cos() * diameter.x, 0., t.sin() * diameter.y) * 0.5
        };
        for i in 0..sides {
            let a = ring(i);
            let b = ring((i + 1) % sides);
            self.tri(base, base + a, base + b, c);
            self.tri(top_center, top_center + b * top, top_center + a * top, c);
            self.quad(
                [
                    base + a,
                    top_center + a * top,
                    top_center + b * top,
                    base + b,
                ],
                c,
            );
        }
    }
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, c: Paint) {
        let n = (b - a).normalize_or_zero();
        let u = n
            .cross(if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X })
            .normalize_or_zero()
            * r;
        let v = n.cross(u);
        let sides = if self.distant { 4 } else { 6 };
        let ray = |i: usize| {
            let t = std::f32::consts::TAU * i as f32 / sides as f32;
            u * t.cos() + v * t.sin()
        };
        for i in 0..sides {
            let x = ray(i);
            let y = ray(i + 1);
            self.quad([a + x, a + y, b + y, b + x], c)
        }
    }
}

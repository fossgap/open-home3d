use super::*;

/// A builder in local, metre-scale object coordinates. Every three vertices form one triangle.
pub(super) struct Builder<'a> {
    pub part: &'a mut Part,
    pub center: Vec3,
    pub rotation: Mat3,
    pub distant: bool,
}
impl<'a> Builder<'a> {
    pub fn new(part: &'a mut Part, center: Vec3, yaw: f32) -> Self {
        Self {
            part,
            center,
            rotation: Mat3::from_rotation_y(-yaw),
            distant: false,
        }
    }
    pub fn tri_uv(&mut self, pts: [Vec3; 3], n: Vec3, c: Paint, uv: [Vec2; 3]) {
        let n = self.rotation * n;
        let scale = self
            .part
            .surface
            .repeat
            .map_or(Vec2::ONE, |[w, h]| vec2(1000. / w, 1000. / h));
        for (v, t) in pts.into_iter().zip(uv) {
            self.part.vertices.push(Vertex {
                position: self.center + self.rotation * v,
                normal: n,
                color: c,
                uv: t * scale,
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
        self.tri_uv([a, b, c], n, paint, [Vec2::Y, Vec2::ONE, Vec2::X]);
        self.tri_uv([a, c, d], n, paint, [Vec2::Y, Vec2::X, Vec2::ZERO]);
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
    /// Bevelled upholstery with an octagonal plan and two bevels.
    pub fn soft(&mut self, at: Vec3, size: Vec3, r: f32, c: Paint) {
        if self.distant {
            return self.block(at, size, c);
        }
        let r = r.min(size.min_element() * 0.32);
        let [w, h, d] = (size * 0.5).to_array();
        let ring = |y: f32, inset: f32| {
            let (x, z) = (w - inset, d - inset);
            let k = r - inset * 0.6;
            [
                (-x + k, -z),
                (x - k, -z),
                (x, -z + k),
                (x, z - k),
                (x - k, z),
                (-x + k, z),
                (-x, z - k),
                (-x, -z + k),
            ]
            .map(|(x, z)| at + vec3(x, y, z))
        };
        let rings = [
            ring(-h, r * 0.64),
            ring(-h + r, 0.),
            ring(h - r, 0.),
            ring(h, r * 0.64),
        ];
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.tri(at - Vec3::Y * h, rings[0][i], rings[0][j], c);
            self.tri(at + Vec3::Y * h, rings[3][j], rings[3][i], c);
            for k in 0..3 {
                self.quad(
                    [rings[k][i], rings[k + 1][i], rings[k + 1][j], rings[k][j]],
                    c,
                )
            }
        }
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

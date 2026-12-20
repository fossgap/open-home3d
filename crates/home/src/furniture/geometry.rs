use super::*;
use crate::scene::{Builder, Part, Role, Scene, Vertex};
use glam::{Mat3, Vec2, Vec3, vec2, vec3};
use std::f32::consts::{PI, TAU};

/// Work in local millimetres until the last transform. The scene uses Y up.
fn xyz([right, front, up]: [f32; 3]) -> Vec3 {
    vec3(right, up, front)
}
fn mm(v: Vec3) -> [f64; 3] {
    [v.x, v.z, v.y].map(|n| (n as f64 * 100.).round() / 100.)
}
fn bounds3(vertices: &[Vertex]) -> (Vec3, Vec3) {
    vertices.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), v| (lo.min(v.position), hi.max(v.position)),
    )
}

impl Design {
    pub(super) fn geometry(&self) -> Result<(Scene, Metrics)> {
        self.validate()?;
        let mut scene = Scene::default();
        for (i, material) in self.materials.iter().enumerate() {
            let mut part = Part::new(i as Id + 1, &Surface::new(material.paint(), Finish::Matte));
            if material.glass {
                part.role = Role::Glass(None);
            }
            scene.parts.push(part);
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let (mut triangles, mut copies) = (0, 0);
        for c in &self.parts {
            let mat = self
                .materials
                .iter()
                .position(|m| m.name == c.material)
                .ok_or("Unknown material.")?;
            let part = &mut scene.parts[mat];
            let start = part.vertices.len();
            c.generate(part).map_err(|e| format!("{} · {e}", c.name))?;
            let added = part.vertices.len() - start;
            if added == 0 || triangles + added / 3 * c.count > MAX_TRIANGLES {
                return Err(format!(
                    "Use 1–{MAX_TRIANGLES} triangles. Reduce the repetitions or mesh complexity."
                ));
            }
            triangles += added / 3 * c.count;
            copies += c.count;
            let (min, max) = bounds3(&part.vertices[start..]);
            let pivot = (min + max) * 0.5;
            let [x, y, z] = c.rotate.map(|a| -a.to_radians());
            let rotation =
                Mat3::from_rotation_y(z) * Mat3::from_rotation_z(y) * Mat3::from_rotation_x(x);
            for v in &mut part.vertices[start..] {
                v.position = rotation * (v.position - pivot) + pivot + xyz(c.at);
                v.normal = rotation * v.normal;
                if c.vertical_grain {
                    v.uv = vec2(v.uv.y, 1. - v.uv.x);
                }
            }
            for n in 1..c.count {
                part.vertices.extend_from_within(start..start + added);
                for v in &mut part.vertices[start + n * added..] {
                    v.position += xyz(c.step) * n as f32;
                }
            }
            for v in &mut part.vertices[start..] {
                if !v.position.is_finite()
                    || v.position.abs().max_element() > 100_000.
                    || !v.uv.is_finite()
                    || !v.normal.is_finite()
                {
                    return Err(format!("{} exceeds the furniture bounds.", c.name));
                }
                lo = lo.min(v.position);
                hi = hi.max(v.position);
            }
        }
        let size = mm(hi - lo);
        if !size.iter().all(|n| (0.1..=100_000.).contains(n)) {
            return Err(
                "The finished piece must have width, depth and height between 0.1 and 100000 mm."
                    .into(),
            );
        }
        scene.parts.retain(|p| !p.vertices.is_empty());
        // Keep the pivot of the portable GLB at floor level, centred in plan.
        let origin = vec3((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
        for v in scene.parts.iter_mut().flat_map(|p| &mut p.vertices) {
            v.position = (v.position - origin) * 0.001;
        }
        Ok((
            scene,
            Metrics {
                min: mm(lo),
                size,
                triangles,
                copies,
            },
        ))
    }
}

impl Component {
    fn generate(&self, part: &mut Part) -> Result<()> {
        use Shape::*;
        let color = part.surface.color;
        let mut b = Builder::new(part, Vec3::ZERO, 0.);
        for v in [
            self.at,
            self.step,
            self.rotate,
            self.end.unwrap_or_default(),
        ] {
            if !xyz(v).is_finite() || xyz(v).abs().max_element() > 100_000. {
                return Err("Invalid component coordinates or rotation.".into());
            }
        }
        if (self.end.is_some() && !matches!(self.shape, Beam | Rod))
            || (self.radius.is_some() && !matches!(self.shape, Box | Frame | Beam))
            || (self.thickness.is_some() && !matches!(self.shape, Frame | Drawer | Beam | Rod))
            || (self.rail_height.is_some() && self.shape != Frame)
            || ((self.extension.is_some() || self.body_height.is_some()) && self.shape != Drawer)
            || (self.top_scale.is_some() && self.shape != Cylinder)
            || ((!self.outline.is_empty() || !self.holes.is_empty() || self.notch.is_some())
                && !matches!(self.shape, Panel | Drawer | Box))
            || ((!self.vertices.is_empty() || !self.triangles.is_empty() || !self.uv.is_empty())
                && self.shape != Mesh)
        {
            return Err("Use only properties supported by this shape.".into());
        }
        let radius = self.radius.unwrap_or(0.);
        if !(0.0..=50_000.).contains(&radius) {
            return Err("Use a nonnegative edge radius.".into());
        }
        if matches!(self.shape, Beam | Rod | Mesh) {
            if self.size.is_some() {
                return Err("Use end and thickness for beams or rods, vertices and triangles for a mesh. Omit size.".into());
            }
            if self.shape == Mesh {
                return self.mesh(&mut b, color);
            }
            let axis = xyz(self.end.ok_or("Specify an end point.")?) - xyz(self.at);
            let d = self.thickness.ok_or("Specify thickness in mm.")?;
            if !(0.1..=100_000.).contains(&d) || axis.length() < 0.1 || radius > d * 0.5 {
                return Err("Check beam length, thickness and edge radius.".into());
            }
            let up = axis.normalize();
            let x = up
                .cross(if up.z.abs() < 0.95 { Vec3::Z } else { Vec3::X })
                .normalize();
            let basis = Mat3::from_cols(x, up, x.cross(up));
            let size = vec3(d, axis.length(), d);
            let start = b.part.vertices.len();
            if self.shape == Beam {
                block(&mut b, -size * 0.5, size, radius, color);
            } else {
                round(&mut b, -size * 0.5, size, Some(1.), color);
            }
            for v in &mut b.part.vertices[start..] {
                v.position = basis * v.position + axis * 0.5;
                v.normal = basis * v.normal;
            }
            return Ok(());
        }
        let size = xyz(self
            .size
            .ok_or("Specify size [width,depth,height] in mm.")?);
        if !size.is_finite()
            || size.min_element() < 0.1
            || size.max_element() > 100_000.
            || radius > size.min_element() * 0.5
        {
            return Err(
                "Check positive size and radius, which cannot exceed half the smallest side."
                    .into(),
            );
        }
        let [w, h, d] = size.to_array();
        let detailed = !self.outline.is_empty() || !self.holes.is_empty() || self.notch.is_some();
        match self.shape {
            Box if !detailed => block(&mut b, Vec3::ZERO, size, radius, color),
            Box | Panel => {
                if radius > 0. {
                    return Err("Use an outline to round a cut panel.".into());
                }
                self.panel(&mut b, Vec3::ZERO, size, color)?;
            }
            Frame => {
                let t = self.thickness.ok_or("Specify square bar thickness.")?;
                let rail = self.rail_height.unwrap_or(0.);
                if !(0.1..size.min_element() * 0.5).contains(&t)
                    || !(0.0..=h - 2. * t).contains(&rail)
                    || radius > t * 0.5
                {
                    return Err(
                        "Check frame thickness, corner radius and lower rail height.".into(),
                    );
                }
                for x in [0., w - t] {
                    for z in [0., d - t] {
                        block(&mut b, vec3(x, 0., z), vec3(t, h, t), radius, color);
                    }
                    for y in [rail, h - t] {
                        block(&mut b, vec3(x, y, t), vec3(t, t, d - 2. * t), radius, color);
                    }
                }
                for y in [rail, h - t] {
                    for z in [0., d - t] {
                        block(&mut b, vec3(t, y, z), vec3(w - 2. * t, t, t), radius, color);
                    }
                }
            }
            Drawer => {
                let t = self
                    .thickness
                    .unwrap_or(12_f32.min(size.min_element() * 0.15));
                let open = self.extension.unwrap_or(0.);
                let body = self.body_height.unwrap_or(h * 0.72);
                if !(0.1..size.min_element() * 0.5).contains(&t)
                    || !(0.0..=d).contains(&open)
                    || !(2. * t..=h).contains(&body)
                {
                    return Err("Check the drawer board thickness, body height and extension (0 to depth in mm).".into());
                }
                // Independent hollow box, with the front at +depth. The
                // opening is a through-cut, never a painted imitation.
                let origin = vec3(0., 0., open);
                block(&mut b, origin, vec3(w, t, d - t), 0., color);
                block(
                    &mut b,
                    origin + vec3(t, t, 0.),
                    vec3(w - 2. * t, body - t, t),
                    0.,
                    color,
                );
                for x in [0., w - t] {
                    block(
                        &mut b,
                        origin + vec3(x, t, 0.),
                        vec3(t, body - t, d - t),
                        0.,
                        color,
                    );
                }
                self.panel(&mut b, origin + vec3(0., 0., d - t), vec3(w, h, t), color)?;
            }
            Cylinder => {
                let top = self.top_scale.unwrap_or(1.);
                if !(0.0..=8.).contains(&top) {
                    return Err("Use a top_scale between 0 and 8.".into());
                }
                round(&mut b, Vec3::ZERO, size, Some(top), color);
            }
            Ellipsoid => round(&mut b, Vec3::ZERO, size, None, color),
            Mesh | Beam | Rod => unreachable!(),
        }
        Ok(())
    }

    fn mesh(&self, b: &mut Builder<'_>, color: Paint) -> Result<()> {
        if !(3..=1024).contains(&self.vertices.len())
            || !(1..=2048).contains(&self.triangles.len())
            || self
                .vertices
                .iter()
                .any(|&v| !xyz(v).is_finite() || xyz(v).abs().max_element() > 100_000.)
            || !(self.uv.is_empty()
                || (self.uv.len() == self.vertices.len()
                    && self.uv.iter().flatten().all(|v| (0.0..=1.).contains(v))))
        {
            return Err("Use 3–1024 local vertices, 1–2048 triangles and one optional UV pair in [0,1] per vertex.".into());
        }
        let start = b.part.vertices.len();
        for &[a, b2, c] in &self.triangles {
            // Swapping the depth and up axes reverses handedness.
            let ids = [a, c, b2];
            if ids.iter().any(|&i| i >= self.vertices.len()) {
                return Err("Triangle indices are zero-based and must reference vertices.".into());
            }
            let pts = ids.map(|i| xyz(self.vertices[i]));
            let n = (pts[1] - pts[0])
                .cross(pts[2] - pts[0])
                .try_normalize()
                .ok_or("Remove zero-area triangles.")?;
            let uv = ids.map(|i| self.uv.get(i).copied().map(Vec2::from).unwrap_or_default());
            b.tri_uv(pts, n, color, uv);
        }
        if self.uv.is_empty() {
            let vertices = &mut b.part.vertices[start..];
            let (lo, hi) = bounds3(vertices);
            project(vertices, lo, hi - lo);
        }
        Ok(())
    }

    fn panel(&self, b: &mut Builder<'_>, at: Vec3, size: Vec3, color: Paint) -> Result<()> {
        let w = size.x as f64;
        let h = size.y as f64;
        let d = size.z;
        if self.outline.is_empty() && self.holes.is_empty() && self.notch.is_none() {
            block(b, at, size, 0., color);
            return Ok(());
        }
        let mut outer = if self.outline.is_empty() {
            vec![Point::ZERO, pt(w, 0.), pt(w, h)]
        } else {
            if self.notch.is_some() {
                return Err("Use either a custom outline or a notch.".into());
            }
            self.outline.clone()
        };
        if let Some([width, drop]) = self.notch {
            let (width, drop) = (width as f64, drop as f64);
            if !(4.0..w - 1.).contains(&width) || !(2.0..h - 0.5).contains(&drop) {
                return Err("Notch [width,drop] must fit within the top edge of the panel.".into());
            }
            // Sample a half ellipse from right to left along the top edge.
            for k in 0..=20 {
                let t = std::f64::consts::PI * k as f64 / 20.;
                outer.push(pt(w * 0.5 + width * 0.5 * t.cos(), h - drop * t.sin()));
            }
        }
        if self.outline.is_empty() {
            outer.push(pt(0., h));
        }
        let mut region = Region {
            outer,
            holes: self.holes.clone(),
        };
        if region.holes.len() > 16 || region.rings().map(<[_]>::len).sum::<usize>() > 512 {
            return Err("Use at most 16 holes and 512 panel points.".into());
        }
        // Use the same intersection and nesting checks as a floor plan,
        // in tenths of a millimetre so small hardware cutouts are valid.
        const SCALE: f64 = 10.;
        for (i, poly) in std::iter::once(&mut region.outer)
            .chain(&mut region.holes)
            .enumerate()
        {
            if poly.first() == poly.last() {
                poly.pop();
            }
            for p in &mut *poly {
                if p.x < -0.001 || p.y < -0.001 || p.x > w + 0.001 || p.y > h + 0.001 {
                    return Err("The outline and holes must fit inside the panel size.".into());
                }
                *p *= SCALE;
            }
            if !simple_polygon(poly) {
                return Err(
                    "Use a simple outline and holes in local [right,up] mm within the panel size."
                        .into(),
                );
            }
            if (signed_area(poly) > 0.) != (i == 0) {
                poly.reverse();
            }
        }
        if !region.holes.iter().enumerate().all(|(i, hole)| {
            inside(hole[0], &region.outer)
                && crate::geometry::separate(hole, &region.outer)
                && region.holes[..i]
                    .iter()
                    .all(|q| crate::geometry::disjoint(hole, q))
        }) {
            return Err("Through holes must lie fully inside the outline, clear of each other and its edges.".into());
        }
        let (points, indices) = region.triangles()?;
        if indices.is_empty() {
            return Err("The panel has no visible surface.".into());
        }
        let point = |p: Point, z| at + vec3((p.x / SCALE) as f32, (p.y / SCALE) as f32, z);
        let start = b.part.vertices.len();
        for tri in indices.chunks_exact(3) {
            let [a, mut q, mut c] = [0, 1, 2].map(|i| points[tri[i] as usize]);
            if (q - a).perp_dot(c - a) < 0. {
                std::mem::swap(&mut q, &mut c);
            }
            b.tri(point(a, d), point(q, d), point(c, d), color);
            b.tri(point(a, 0.), point(c, 0.), point(q, 0.), color);
        }
        project(&mut b.part.vertices[start..], at, size);
        for ring in region.rings() {
            for (p, q) in edges(ring) {
                b.panel(
                    [point(p, 0.), point(q, 0.), point(q, d), point(p, d)],
                    color,
                );
            }
        }
        Ok(())
    }
}

fn block(b: &mut Builder<'_>, at: Vec3, size: Vec3, radius: f32, color: Paint) {
    let start = b.part.vertices.len();
    let center = at + size * 0.5;
    if radius > 0. {
        b.soft(center, size, radius, color);
    } else {
        b.block(center, size, color);
    }
    project(&mut b.part.vertices[start..], at, size);
}

// Map each face independently so a chip sampled from a photo always fills
// the panel. Keep UVs inside one tile of the importer's packed atlas.
fn project(vertices: &mut [Vertex], lo: Vec3, size: Vec3) {
    for tri in vertices.chunks_exact_mut(3) {
        let n = (tri[1].position - tri[0].position)
            .cross(tri[2].position - tri[0].position)
            .abs();
        for v in tri {
            let p = ((v.position - lo) / size.max(Vec3::splat(1e-6))).clamp(Vec3::ZERO, Vec3::ONE);
            v.uv = if n.z >= n.x.max(n.y) {
                vec2(p.x, 1. - p.y)
            } else if n.y >= n.x {
                vec2(p.x, p.z)
            } else {
                vec2(p.z, 1. - p.y)
            };
        }
    }
}

// One continuous side with analytic normals. A missing taper denotes
// an ellipsoid. Add separate, flat end caps to a cylinder or cone.
fn round(b: &mut Builder<'_>, at: Vec3, size: Vec3, taper: Option<f32>, color: Paint) {
    let r = size * 0.5;
    let center = at + r;
    let rows = if taper.is_some() { 1 } else { 12 };
    let sides = 24;
    let point = |i: usize, j: usize| {
        let u = i as f32 / sides as f32;
        let v = j as f32 / rows as f32;
        let (sin, cos) = (TAU * (i % sides) as f32 / sides as f32).sin_cos();
        let (p, n) = if let Some(top) = taper {
            let a = 1. + (top - 1.) * v;
            (
                vec3(cos * a, 2. * v - 1., sin * a),
                vec3(cos, (1. - top) * 0.5, sin),
            )
        } else {
            let (y, a) = ((v - 0.5) * PI).sin_cos();
            let a = if j == 0 || j == rows { 0. } else { a };
            let p = vec3(cos * a, y, sin * a);
            (p, p)
        };
        (center + p * r, (n / r).normalize(), vec2(u, 1. - v))
    };
    for i in 0..sides {
        for j in 0..rows {
            let grid = [
                point(i, j),
                point(i, j + 1),
                point(i + 1, j + 1),
                point(i + 1, j),
            ];
            for ids in [[0, 1, 2], [0, 2, 3]] {
                let tri = ids.map(|k| grid[k]);
                if tri[0].0 == tri[1].0 || tri[0].0 == tri[2].0 || tri[1].0 == tri[2].0 {
                    continue;
                }
                let first = b.part.vertices.len();
                b.tri_uv(tri.map(|v| v.0), tri[0].1, color, tri.map(|v| v.2));
                for (v, (_, n, _)) in b.part.vertices[first..].iter_mut().zip(tri) {
                    v.normal = n;
                }
            }
        }
        if let Some(top) = taper {
            for (row, scale, sign) in [(0, 1., -1.), (1, top, 1.)] {
                if scale == 0. {
                    continue;
                }
                let mut pts = [
                    center + Vec3::Y * r.y * sign,
                    point(i, row).0,
                    point(i + 1, row).0,
                ];
                if row == 1 {
                    pts.swap(1, 2);
                }
                let uv = pts.map(|p| {
                    vec2(
                        (p.x - center.x) / (size.x * scale) + 0.5,
                        (p.z - center.z) / (size.z * scale) + 0.5,
                    )
                    .clamp(Vec2::ZERO, Vec2::ONE)
                });
                b.tri_uv(pts, Vec3::Y * sign, color, uv);
            }
        }
    }
}

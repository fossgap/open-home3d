//! Shared colour-map filtering and surface response with ray.wgsl.
use super::*;

impl World<'_> {
    pub(super) fn environment_sample(&self, image: &RgbaImage, ray: Vec3) -> Vec3 {
        let u = ray.x.atan2(-ray.z) / std::f32::consts::TAU + 0.5 - self.sky_turn;
        let v = ray.y.clamp(-1., 1.).acos() / std::f32::consts::PI;
        let pad = 0.5 / image.height() as f32;
        let uv = Vec2::new(u, v.clamp(pad, 1. - pad));
        Footprint::new(image, uv).filter(image)
    }
    pub(super) fn backdrop(&self, ray: Vec3) -> Vec3 {
        let glow = ray.dot(self.sun).max(0.).powi(180) * 1.6 * (self.sun.y * 15.).clamp(0., 1.);
        let sky = linear(self.environment_sample(&self.environment.display, ray));
        scene::sky_tint(self.sun) * (sky * self.sky_gain + vec3(1., 0.78, 0.52) * glow)
    }
}

struct Footprint {
    x: [u32; 2],
    y: [u32; 2],
    u: f32,
    v: f32,
}
impl Footprint {
    fn new(map: &RgbaImage, uv: Vec2) -> Self {
        let coords = |f: f32, size: u32| {
            let at = f.rem_euclid(1.) * size as f32 + 0.5;
            let right = (at as u32).min(size);
            (
                [
                    if right == 0 { size - 1 } else { right - 1 },
                    if right == size { 0 } else { right },
                ],
                at.fract(),
            )
        };
        let (x, u) = coords(uv.x, map.width());
        let (y, v) = coords(uv.y, map.height());
        Self { x, y, u, v }
    }
    fn filter(&self, map: &RgbaImage) -> Vec3 {
        let get = |x, y| {
            let [r, g, b, _] = map[(x, y)].0;
            vec3(r as f32, g as f32, b as f32)
        };
        let row = |y| get(self.x[0], y).lerp(get(self.x[1], y), self.u);
        row(self.y[0]).lerp(row(self.y[1]), self.v) / 255.
    }
}

pub(super) fn mirror(item: &crate::Item, face: &[scene::Vertex]) -> bool {
    let (s, c) = (item.angle.to_radians() as f32).sin_cos();
    let axis = vec3(-s, 0., c);
    // Filter the plated face itself. The wood surround, handles and back of
    // the same piece must retain their own colour and surface response.
    let z = (face[0].position - scene::xyz(item.pos, 0.)).dot(axis) / (item.depth as f32 * 0.001);
    let at_front = if item.kind == "medicine" {
        (0.4..0.44).contains(&z)
    } else {
        z > 0.47
    };
    at_front && face[0].normal.dot(axis) > 0.99
}

impl View<'_> {
    pub(super) fn finish(
        &self,
        hit: Hit,
        normal: Vec3,
        dir: Vec3,
        detail: bool,
    ) -> (Vec3, Vec3, Material) {
        let w = self.world;
        let tr = &w.tris[hit.index];
        let mut mat = w.material[tr.part];
        let tri = &w.scene.parts[tr.part].vertices[tr.vertex..tr.vertex + 3];
        let [a, b, c] = [1. - hit.local.x - hit.local.y, hit.local.x, hit.local.y];
        let mut base = rgb(tri[0].color);
        if tri[1].color != tri[0].color || tri[2].color != tri[0].color {
            base = base * a + rgb(tri[1].color) * b + rgb(tri[2].color) * c;
        }
        let uv = tri[0].uv * a + tri[1].uv * b + tri[2].uv * c;
        let sample = |index: usize| {
            let image = &w.textures[index];
            Footprint::new(image, uv).filter(image)
        };
        if let Some(map) = mat.texture {
            base *= linear(sample(map));
        }
        if let Some(index) = mat.properties {
            let orm = sample(index);
            mat.ambient = orm.x;
            mat.roughness *= orm.y;
            mat.metallic = (mat.metallic * orm.z * 255.).round() / 255.;
            mat.reflect = crate::Optics::reflect(mat.roughness, mat.metallic);
        }
        if let Some(index) = mat.glow {
            mat.emission *= linear(sample(index));
        }
        let Some(texture) = mat.relief.filter(|_| detail && !tr.mirror) else {
            return (base, normal, mat);
        };
        let (tangent, valid) = scene::tangent_frame(
            tr.u,
            tr.v,
            tri[1].uv - tri[0].uv,
            tri[2].uv - tri[0].uv,
            normal,
        );
        if !valid {
            return (base, normal, mat);
        }
        let [x, y, z, sign] = tangent;
        let right = vec3(x, y, z);
        let up = normal.cross(right) * sign;
        let local = sample(texture) * 2. - Vec3::ONE;
        let n = (right * local.x + up * local.y + normal * local.z).normalize_or_zero();
        // Keep grazing highlights on the viewed side. The smooth normal is
        // still used for shadow offsets, contact probes and the light grid.
        (base, if n.dot(dir) < -0.001 { n } else { normal }, mat)
    }
}

impl Material {
    pub(super) fn reflection(&self, base: Vec3, facing: f32, mirror: bool) -> Vec3 {
        if mirror {
            return Vec3::splat(0.94);
        }
        if self.reflect == 0. {
            return Vec3::ZERO;
        }
        let tint = Vec3::ONE.lerp(base, self.metallic);
        let normal = tint * self.reflect;
        let edge = (1. - facing.clamp(0., 1.)).powi(5) * (1. - self.roughness) * 0.68;
        normal.lerp(Vec3::splat(0.94), edge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_across_texture_boundaries_without_an_edge_or_an_out_of_range_read() {
        let image = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        for uv in [Vec2::ZERO, Vec2::ONE, Vec2::new(-8., 3.4)] {
            let footprint = Footprint::new(&image, uv);
            assert!(
                footprint
                    .filter(&image)
                    .abs_diff_eq(vec3(0.5, 0., 0.5), 1e-5)
            );
        }
    }

    use crate::{make, pt};

    #[test]
    fn only_the_front_plate_reflects_for_each_mirror_model() {
        let home = Project::blank();
        for (kind, range) in [
            ("mirror", 0.78..0.81),
            ("round-mirror", 0.64..0.69),
            ("arched-mirror", 0.79..0.95),
            ("medicine", 0.92..0.94),
        ] {
            for angle in [0., 47., 180., 269.] {
                let mut item = make(kind, 1, pt(3456., 2911.)).unwrap();
                item.angle = angle;
                item.elevation = 1300.;
                let (s, c) = (angle.to_radians() as f32).sin_cos();
                let axis = vec3(-s, 0., c);
                let (mesh, _) = scene::furniture_mesh(&item, &home);
                let mut area = 0.;
                for tri in mesh
                    .vertices
                    .chunks_exact(3)
                    .filter(|tri| mirror(&item, tri))
                {
                    assert!(tri.iter().all(|v| v.normal.dot(axis) > 0.99));
                    let [a, b, c] = [0, 1, 2].map(|i| tri[i].position);
                    area += (b - a).cross(c - a).length() * 0.5;
                }
                let coverage = area as f64 * 1e6 / (item.width * item.height);
                assert!(
                    range.contains(&coverage),
                    "{kind} at {angle} degrees, {coverage}"
                );
            }
        }
    }
}

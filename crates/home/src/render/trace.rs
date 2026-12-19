//! Shared ray scene for offline output, independent of the window GPU. A
//! median-split BVH is built once per job and reused throughout a camera tour.
use crate::{
    Project, Result,
    scene::{self, Scene, Shot},
};
use glam::{Vec2, Vec3, vec3};
use image::RgbaImage;
use std::collections::{BTreeMap, HashSet};
mod daylight;
#[cfg(feature = "gpu")]
pub(super) mod gpu;
mod indirect;
mod response;

#[derive(Clone, Copy)]
pub(super) enum Path<'a> {
    Camera(Option<&'a indirect::Grid>, Vec2, Vec2),
    Reflection(u8),
    Diffuse(Vec3, f32),
    Tail,
}
const EPS: f32 = 0.00045;

#[derive(Clone, Copy)]
struct Triangle {
    part: usize,
    vertex: usize,
    mirror: bool,
    a: Vec3,
    u: Vec3,
    v: Vec3,
}
impl Triangle {
    fn center(&self) -> Vec3 {
        self.a + (self.u + self.v) / 3.
    }
    fn hit(&self, eye: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec2)> {
        let h = dir.cross(self.v);
        let det = self.u.dot(h);
        if det.abs() < 1e-9 {
            return None;
        }
        let origin = eye - self.a;
        let x = origin.dot(h) / det;
        if !(0.0..=1.).contains(&x) {
            return None;
        }
        let q = origin.cross(self.u);
        let y = dir.dot(q) / det;
        if y < 0. || x + y > 1. {
            return None;
        }
        let t = self.v.dot(q) / det;
        (t > EPS && t < max).then_some((t, Vec2::new(x, y)))
    }
}
enum Children {
    Pair(usize, usize, usize),
    Faces(usize, usize),
}
struct Node {
    lo: Vec3,
    hi: Vec3,
    children: Children,
}
fn split(tris: &mut [Triangle], base: usize, nodes: &mut Vec<Node>) -> usize {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut a, mut b) = (lo, hi);
    for tr in tris.iter() {
        let center = tr.center();
        a = a.min(center);
        b = b.max(center);
        for p in [tr.a, tr.a + tr.u, tr.a + tr.v] {
            lo = lo.min(p);
            hi = hi.max(p)
        }
    }
    let extent = b - a;
    let children = if tris.len() <= 6 || extent.max_element() < EPS {
        Children::Faces(base, base + tris.len())
    } else {
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.z > extent.y {
            2
        } else {
            1
        };
        let mid = tris.len() / 2;
        tris.select_nth_unstable_by(mid, |a, b| a.center()[axis].total_cmp(&b.center()[axis]));
        let (left, right) = tris.split_at_mut(mid);
        Children::Pair(
            split(left, base, nodes),
            split(right, base + mid, nodes),
            axis,
        )
    };
    let next = nodes.len();
    nodes.push(Node {
        lo: lo - Vec3::splat(EPS),
        hi: hi + Vec3::splat(EPS),
        children,
    });
    next
}
pub(super) struct World<'a> {
    scene: &'a Scene,
    tris: Vec<Triangle>,
    nodes: Vec<Node>,
    textures: Vec<RgbaImage>,
    material: Vec<Material>,
    sun: Vec3,
    day: f32,
    lights: Vec<scene::Light>,
    panes: Vec<daylight::Pane>,
    environment: std::sync::Arc<scene::EnvironmentMap>,
    sky_turn: f32,
    sky_gain: f32,
}
struct Material {
    texture: Option<usize>,
    relief: Option<usize>,
    metallic: f32,
    fabric: bool,
    glass: bool,
    reflect: f32,
    roughness: f32,
    emit: bool,
}
impl Material {
    // Match the bounded GGX lobe used for the sun and each lamp in ray.wgsl.
    fn highlight(&self, n: Vec3, v: Vec3, l: Vec3) -> f32 {
        if self.reflect == 0. {
            return 0.;
        }
        let half = (v + l).normalize_or_zero();
        let nh = n.dot(half).clamp(0., 1.);
        let nl = n.dot(l).clamp(0.0001, 1.);
        let nv = n.dot(v).clamp(0.0001, 1.);
        let a2 = self.roughness.powi(2).max(0.06).powi(2);
        let d = nh * nh * (a2 - 1.) + 1.;
        let distribution = a2 / (std::f32::consts::PI * d * d);
        let k = (self.roughness + 1.).powi(2) * 0.125;
        let visibility = 0.25 / ((nv * (1. - k) + k) * (nl * (1. - k) + k));
        let f0 = self.reflect * 0.4;
        let fresnel = f0 + (1. - f0) * (1. - v.dot(half)).clamp(0., 1.).powi(5);
        (distribution * visibility * fresnel).min(1.8) * nl
    }
}
pub(super) struct View<'a> {
    world: &'a World<'a>,
    visible: Vec<bool>,
    studio: bool,
    quality: bool,
}
impl<'a> World<'a> {
    pub fn new(p: &Project, s: &'a Scene) -> Result<Self> {
        let count = s.triangles();
        if count == 0 || count > 3_000_000 {
            return Err("Render between 1 and 3 million visible triangles.".into());
        }
        let mut tris = Vec::with_capacity(count);
        let mut material = vec![];
        let mut images = BTreeMap::new();
        let mut textures = vec![];
        let mut bytes = 0;
        let mirrors: BTreeMap<_, _> = p
            .levels
            .iter()
            .flat_map(|l| &l.items)
            .filter(|i| {
                matches!(
                    i.kind.as_str(),
                    "mirror" | "arched-mirror" | "round-mirror" | "medicine"
                )
            })
            .map(|i| (i.id, i))
            .collect();
        let lamps: HashSet<_> = p
            .levels
            .iter()
            .flat_map(|l| &l.items)
            .filter(|i| i.lighting().is_some_and(|s| s.power > 0))
            .map(|i| i.id)
            .collect();
        for (index, part) in s.parts.iter().enumerate() {
            let surface = &part.surface;
            let key = surface
                .texture
                .clone()
                .unwrap_or_else(|| format!("{:?}", surface.finish));
            let texture = *images.entry(key).or_insert_with(|| {
                scene::image_for(p, surface).map(|img| {
                    bytes += img.as_raw().len();
                    textures.push(img);
                    textures.len() - 1
                })
            });
            let relief = if texture.is_some() && surface.texture.is_none() {
                *images
                    .entry(format!("Relief:{:?}", surface.finish))
                    .or_insert_with(|| {
                        scene::normal_map(surface).map(|normal| {
                            bytes += normal.as_raw().len();
                            textures.push(normal.clone());
                            textures.len() - 1
                        })
                    })
            } else {
                None
            };
            if bytes > 384 * 1024 * 1024 {
                return Err("Reduce texture sizes or render one level at a time.".into());
            }
            material.push(Material {
                texture,
                glass: part.role.is_glass(),
                relief,
                reflect: surface.reflection(),
                metallic: surface.metallic(),
                fabric: matches!(
                    surface.finish,
                    crate::Finish::Linen | crate::Finish::Velvet | crate::Finish::Carpet
                ),
                roughness: surface.roughness(),
                emit: lamps.contains(&part.id),
            });
            for (i, t) in part.vertices.chunks_exact(3).enumerate() {
                let a = t[0].position;
                tris.push(Triangle {
                    part: index,
                    vertex: i * 3,
                    mirror: mirrors
                        .get(&part.id)
                        .is_some_and(|item| response::mirror(item, t)),
                    a,
                    u: t[1].position - a,
                    v: t[2].position - a,
                })
            }
        }
        let mut nodes = Vec::with_capacity(count / 2);
        split(&mut tris, 0, &mut nodes);
        let sun = Vec3::from_array(p.sun.direction());
        Ok(Self {
            scene: s,
            tris,
            nodes,
            textures,
            material,
            sun,
            day: (sun.y * 5. + 0.08).clamp(0., 1.),
            lights: s.lights.iter().copied().take(24).collect(),
            panes: daylight::Pane::from_scene(s),
            environment: scene::environment(p)?,
            sky_turn: p.sun.horizon.turn as f32 / 360.,
            sky_gain: p.sun.horizon.gain(),
        })
    }
    pub fn view(&self, shot: Shot, quality: bool) -> View<'_> {
        let eye = (shot.pose.eye - shot.pose.target).normalize();
        View {
            world: self,
            studio: shot.cutaway,
            quality,
            visible: self
                .scene
                .parts
                .iter()
                .map(|p| p.visible(eye, shot.cutaway))
                .collect(),
        }
    }
}
#[derive(Clone, Copy)]
enum Ray {
    Nearest,
    Diffuse,
    Sun,
    Lamp(crate::Id),
}
#[derive(Clone, Copy)]
struct Hit {
    index: usize,
    depth: f32,
    local: Vec2,
}
pub(super) struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn unit(&mut self) -> Vec3 {
        let z = 2. * self.next() - 1.;
        let radius = (1. - z * z).sqrt();
        let (s, c) = (self.next() * std::f32::consts::TAU).sin_cos();
        vec3(c * radius, s * radius, z)
    }
}
fn rgb([r, g, b]: [u8; 3]) -> Vec3 {
    linear(vec3(r as f32, g as f32, b as f32) / 255.)
}
fn linear(c: Vec3) -> Vec3 {
    c * (c * (c * 0.305306 + Vec3::splat(0.682171)) + Vec3::splat(0.012523))
}
impl View<'_> {
    /// Near-first traversal. Shadow queries can return at the first blocker
    /// because distance along that ray is already bounded by the light.
    fn cast(&self, eye: Vec3, dir: Vec3, limit: f32, kind: Ray) -> Option<Hit> {
        let shadow = !matches!(kind, Ray::Nearest | Ray::Diffuse);
        let w = self.world;
        let inv = Vec3::from_array(dir.to_array().map(|d| {
            if d.abs() < 1e-12 {
                1e12_f32.copysign(d)
            } else {
                d.recip()
            }
        }));
        let mut stack = [0; 48];
        let mut len = 1;
        stack[0] = w.nodes.len() - 1;
        let mut hit = Hit {
            index: usize::MAX,
            depth: limit,
            local: Vec2::ZERO,
        };
        while len > 0 {
            len -= 1;
            let node = &w.nodes[stack[len]];
            let a = (node.lo - eye) * inv;
            let b = (node.hi - eye) * inv;
            if a.min(b).max_element().max(0.) > a.max(b).min_element().min(hit.depth) {
                continue;
            }
            match node.children {
                Children::Pair(left, right, axis) => {
                    let (back, front) = if dir[axis] >= 0. {
                        (right, left)
                    } else {
                        (left, right)
                    };
                    stack[len] = back;
                    stack[len + 1] = front;
                    len += 2;
                }
                Children::Faces(i, end) => {
                    for index in i..end {
                        let triangle = &w.tris[index];
                        if !self.visible[triangle.part]
                            || !matches!(kind, Ray::Nearest) && w.material[triangle.part].glass
                            || matches!(kind, Ray::Lamp(id) if w.scene.parts[triangle.part].id==id)
                        {
                            continue;
                        }
                        if let Some((depth, local)) = triangle.hit(eye, dir, hit.depth) {
                            hit = Hit {
                                index,
                                depth,
                                local,
                            };
                            if shadow {
                                return Some(hit);
                            }
                        }
                    }
                }
            }
        }
        (hit.index != usize::MAX).then_some(hit)
    }
    fn background(&self, ray: Vec3) -> Vec3 {
        if self.studio {
            vec3(0.017, 0.026, 0.055).lerp(vec3(0.75, 0.808, 0.863), self.world.day)
        } else {
            self.world.backdrop(ray)
        }
    }
    fn normal(&self, hit: Hit, dir: Vec3) -> Vec3 {
        let tr = self.world.tris[hit.index];
        let tri = &self.world.scene.parts[tr.part].vertices[tr.vertex..tr.vertex + 3];
        let uv = hit.local;
        let n = (tri[0].normal * (1. - uv.x - uv.y) + tri[1].normal * uv.x + tri[2].normal * uv.y)
            .normalize_or_zero();
        if n.dot(dir) > 0. { -n } else { n }
    }
    pub(super) fn sample(&self, eye: Vec3, dir: Vec3, random: &mut Rng, path: Path<'_>) -> Vec3 {
        let (kind, depth) = match path {
            Path::Camera(..) => (Ray::Nearest, 0),
            Path::Reflection(depth) => (Ray::Nearest, depth),
            Path::Diffuse(..) | Path::Tail => (Ray::Diffuse, 1),
        };
        let w = self.world;
        let Some(hit) = self.cast(eye, dir, 5000., kind) else {
            return match path {
                Path::Diffuse(n, ratio) => w.sky_sample(eye, n, dir, ratio),
                Path::Tail => w.skylight(dir),
                Path::Reflection(_) if !self.studio => self.background(dir) * (1. + 0.44 * w.day),
                _ => self.background(dir),
            };
        };
        let tr = &w.tris[hit.index];
        let mat = &w.material[tr.part];
        let smooth = self.normal(hit, dir);
        let (base, n) = self.finish(hit, smooth, dir, self.quality && depth == 0);
        let pos = eye + dir * hit.depth;
        let origin = pos + smooth * EPS * 3.;
        let mut reflected = dir - 2. * dir.dot(n) * n;
        if reflected.dot(smooth) <= 0. {
            reflected = dir - 2. * dir.dot(smooth) * smooth;
        }
        if mat.glass {
            if depth >= 3 {
                return self.background(dir);
            }
            let through = self.sample(pos + dir * 0.012, dir, random, Path::Reflection(depth + 1));
            let reflection = if depth == 0 {
                self.sample(origin, reflected, random, Path::Reflection(depth + 1))
            } else {
                self.background(reflected)
            };
            return (through * vec3(0.84, 0.93, 0.98))
                .lerp(reflection, 0.09 + 0.7 * (1. + dir.dot(n)).powi(5));
        }
        let mut ambient =
            vec3(0.115, 0.135, 0.21).lerp(vec3(0.75, 0.79, 0.86), w.day) * (0.81 + n.y * 0.19);
        match path {
            Path::Camera(Some(grid), uv, _) => {
                if let Some(indirect) = grid.estimate(uv, pos, smooth) {
                    ambient = ambient * 0.14 + indirect * 1.08;
                }
            }
            Path::Diffuse(..) => {
                let hemi = (smooth + random.unit()).normalize_or_zero();
                let secondary = self.sample(origin, hemi, random, Path::Tail);
                ambient = ambient * 0.16 + secondary.min(Vec3::splat(5.2)) * 0.84;
            }
            Path::Tail => ambient *= 0.56,
            _ => {}
        }
        if let Path::Camera(_, _, disk) = path
            && self.quality
        {
            // Recover contact shading and nearby reflected colour on details
            // smaller than the indirect lighting grid.
            let hemi = indirect::hemisphere(smooth, disk);
            if let Some(probe) = self.cast(origin, hemi, 0.94, Ray::Nearest) {
                let t = w.tris[probe.index];
                if !w.material[t.part].glass {
                    let other = rgb(w.scene.parts[t.part].vertices[t.vertex].color);
                    let occlusion = (1. - probe.depth / 0.94).max(0.) * 0.72;
                    ambient *= Vec3::ONE - (Vec3::ONE - other * 0.45) * occlusion;
                }
            }
        }
        let mut irradiance = ambient;
        let mut shine = Vec3::ZERO;
        let light = if self.quality {
            (w.sun + random.unit() * 0.023).normalize()
        } else {
            w.sun
        };
        let amount = light.dot(n).max(0.);
        if amount > 0. && w.day > 0. && self.cast(origin, light, 3000., Ray::Sun).is_none() {
            let warm = vec3(1., 0.67 + 0.24 * w.sun.y, 0.42 + 0.38 * w.sun.y);
            irradiance += warm * amount * w.day * 1.62;
            shine += warm
                * if self.quality {
                    mat.highlight(n, -dir, light)
                } else {
                    reflected.dot(light).max(0.).powi(64) * 0.46 * mat.reflect
                };
        }
        for &lamp in &w.lights {
            // Integrate a finite emitter. Ignore just this light's own
            // lampshade, keeping nearby objects eligible to block the ray.
            let mut delta = lamp.position - origin;
            if self.quality {
                delta += random.unit() * lamp.radius;
            }
            let distance = delta.length();
            if !(0.002..5.).contains(&distance) {
                continue;
            }
            let ray = delta / distance;
            let cos = ray.dot(n);
            if cos <= 0.
                || self
                    .cast(origin, ray, distance - EPS, Ray::Lamp(lamp.id))
                    .is_some()
            {
                continue;
            }
            let falloff = (1. - distance * 0.2).powi(2) / (0.32 + distance * distance);
            let energy = lamp.radiance() * (1.6 - w.day * 0.79) * falloff;
            irradiance += energy * cos;
            if self.quality && depth == 0 {
                shine += energy * mat.highlight(n, -dir, ray);
            }
        }
        let mut color = base * irradiance;
        if mat.emit && base.x > 0.68 {
            color += base * vec3(1., 0.78, 0.45) * 0.75
        }
        let facing = (-dir.dot(n)).clamp(0., 1.);
        if mat.fabric && depth == 0 && self.quality {
            color += (Vec3::splat(0.3) + base * 0.7) * irradiance * (1. - facing).powi(3) * 0.26;
        }
        if depth == 0 && (tr.mirror || mat.reflect > 0.) {
            let mut r = reflected;
            if self.quality && !tr.mirror {
                let rough = (r + random.unit() * mat.roughness.powi(2)).normalize_or_zero();
                if rough.dot(smooth) > 0. {
                    r = rough;
                }
            }
            let reflection = self.sample(origin, r, random, Path::Reflection(depth + 1));
            let weight = mat.reflection(base, facing, tr.mirror);
            let tint = Vec3::ONE.lerp(base, mat.metallic);
            color += (reflection - color) * weight + shine * tint;
        }
        color
    }
}
pub(super) fn srgb(v: f32) -> u8 {
    let v = if v > 0.76 {
        0.76 + 0.24 * (1. - (-(v - 0.76) / 0.31).exp())
    } else {
        v.max(0.)
    };
    ((1.055 * v.powf(1. / 2.4) - 0.055).max(0.) * 255.).round() as u8
}

//! Triangle generation is independent of the window, graphics adapter and file format.
//! World coordinates are metres, with Y up and plan north along negative Z.
use crate::*;
use glam::{Mat3, Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

mod accents;
use accents::Accents;
mod architecture;
mod casework;
mod collection;
mod contacts;
pub use contacts::ContactMap;
mod environment;
pub use environment::{EnvironmentMap, environment, load_panorama};
mod frames;
mod furnishings;
mod imports;
pub(crate) use imports::cluster;
mod lamps;
#[cfg(feature = "gpu")]
pub(crate) use lamps::LampRecord;
pub use lamps::LightTree;
mod materials;
mod primitives;
mod roofs;
mod scenery;
mod structure;
mod upholstery;
pub(crate) use architecture::wall_span;
pub use architecture::{Cell, wall_cells};
pub(crate) use furnishings::preview_with_depth;
pub use furnishings::{distant_furniture, furniture_mesh, photo_preview_mesh};
pub(crate) use materials::tangent_frame;
pub use materials::{finish_preview, image_for, map_image, map_key, normal_map, pattern, tangent};
pub(crate) use primitives::Builder;
pub use scenery::{scenery, sky_color, sky_tint};
use upholstery::Pad;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub color: Paint,
    /// A luminous bulb or translucent shade, never the metal stand or cord.
    pub diffuser: bool,
    pub uv: Vec2,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Role {
    #[default]
    Solid,
    /// Exterior wall normal facing outwards in plan space.
    Exterior(Vec2),
    Ceiling,
    /// A pane follows the same cutaway rule as its frame.
    Glass(Option<Vec2>),
}
impl Role {
    pub fn is_glass(self) -> bool {
        matches!(self, Self::Glass(_))
    }
    pub fn exterior(self) -> Option<Vec2> {
        match self {
            Self::Exterior(n) | Self::Glass(Some(n)) => Some(n),
            _ => None,
        }
    }
    pub fn visible(self, to_eye: Vec3, cutaway: bool) -> bool {
        !cutaway
            || (self != Self::Ceiling
                && self
                    .exterior()
                    .is_none_or(|dir| dir.dot(vec2(to_eye.x, to_eye.z)) < 0.08))
    }
}
#[derive(Clone, Debug)]
pub struct Part {
    /// Runtime identity of this mesh build, separate from persistent object IDs.
    pub generation: u64,
    pub id: Id,
    pub role: Role,
    pub surface: Surface,
    /// Additive radiance in linear RGB. A switched-off diffuser has zero radiance.
    pub emission: Vec3,
    pub vertices: Vec<Vertex>,
    accents: Accents,
}
impl Part {
    pub fn new(id: Id, surface: &Surface) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            id,
            role: Role::Solid,
            surface: surface.clone(),
            emission: if surface.map(MapChannel::Emissive).is_some() {
                Vec3::ONE
            } else {
                Vec3::ZERO
            },
            vertices: vec![],
            accents: Accents::Base,
        }
    }
    // Split only after fitting the complete fixture to its measured bounds.
    fn components(mut self, item: &Item) -> Vec<Self> {
        if let Some(settings) = item.lighting()
            && self.vertices.iter().any(|v| v.diffuser)
        {
            let mut source = Part::new(self.id, &self.surface);
            source.emission = lamp_radiance(settings) * 1.7;
            self.vertices.retain(|v| {
                if v.diffuser {
                    source.vertices.push(*v);
                }
                !v.diffuser
            });
            if item.model.is_none() && matches!(item.kind.as_str(), "lamp" | "light") {
                self.surface = Surface::new([184, 143, 80], Finish::Brass);
                self.emission = Vec3::ZERO;
            }
            return vec![self, source];
        }
        self.split_details()
    }
    pub fn diffuser(&self) -> bool {
        self.vertices.first().is_some_and(|v| v.diffuser)
    }
    /// Keep a one-to-one mapping between the near and far batches. Otherwise
    /// reducing detail draws a second, glowing copy of the complete fixture.
    pub fn distant(&self, item: &Item, p: &Project) -> Option<Self> {
        let mut part = distant_furniture(item, p)?;
        if matches!(part.accents, Accents::Ranges(_)) || self.detail_finish().is_some() {
            return part
                .split_details()
                .into_iter()
                .find(|p| p.detail_finish() == self.detail_finish());
        }
        if item.lighting().is_some() {
            let lit = self.diffuser();
            part.vertices.retain(|v| v.diffuser == lit);
            part.emission = self.emission;
            part.surface = self.surface.clone();
        }
        (!part.vertices.is_empty()).then_some(part)
    }
    pub fn visible(&self, to_eye: Vec3, cutaway: bool) -> bool {
        self.role.visible(to_eye, cutaway)
    }
    pub fn triangle_count(&self) -> usize {
        self.vertices.len() / 3
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.vertices.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| (lo.min(v.position), hi.max(v.position)),
        )
    }
    pub fn intersect(&self, eye: Vec3, dir: Vec3) -> Option<f32> {
        self.intersect_with_bounds(eye, dir, self.bounds())
    }
    /// Reuse this part's bounds across pointer rays while the mesh is unchanged.
    pub fn intersect_with_bounds(&self, eye: Vec3, dir: Vec3, (a, b): (Vec3, Vec3)) -> Option<f32> {
        let lo = (a - eye) / dir;
        let hi = (b - eye) / dir;
        if lo.min(hi).max_element() > lo.max(hi).min_element() {
            return None;
        }
        self.vertices
            .chunks_exact(3)
            .filter_map(|t| ray_triangle(eye, dir, t))
            .min_by(f32::total_cmp)
    }
}
pub fn ray_triangle(o: Vec3, d: Vec3, tri: &[Vertex]) -> Option<f32> {
    let a = tri[0].position;
    let e1 = tri[1].position - a;
    let e2 = tri[2].position - a;
    let cross = d.cross(e2);
    let det = e1.dot(cross);
    if det.abs() < 1e-8 {
        return None;
    }
    let offset = o - a;
    let u = offset.dot(cross) / det;
    if !(0.0..=1.).contains(&u) {
        return None;
    }
    let q = offset.cross(e1);
    let v = d.dot(q) / det;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = e2.dot(q) / det;
    (t > 1e-4).then_some(t)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub id: Id,
    pub radius: f32,
    pub position: Vec3,
    pub settings: LampSettings,
}
fn lamp_radiance(settings: LampSettings) -> Vec3 {
    Vec3::from_array(settings.color.map(|n| n as f32 / 255.)) * settings.power as f32 / 100.
}
impl Light {
    pub fn radiance(self) -> Vec3 {
        lamp_radiance(self.settings)
    }
}
#[derive(Default, Debug)]
pub struct Scene {
    models: imports::Imports,
    cuts: ThroughCuts,
    pub parts: Vec<Part>,
    pub lights: Vec<Light>,
    pub warnings: Vec<String>,
}
impl Scene {
    pub fn build(p: &Project, level: usize) -> Self {
        Self::update(p, level, None)
    }
    /// Reuse unchanged mesh buffers when the user edits another object.
    /// The caller supplies the previous floor and its associated scene together.
    pub fn update(p: &Project, level: usize, previous: Option<(Level, Self)>) -> Self {
        Self::update_with_links(&p.for_display(), level, previous, &[])
    }
    fn update_with_links(
        p: &Project,
        level: usize,
        previous: Option<(Level, Self)>,
        links: &[Stairway],
    ) -> Self {
        let l = &p.levels[level];
        let mut scene = Self {
            cuts: p.through_cuts(l),
            ..Default::default()
        };
        if scene.cuts.limited {
            scene
                .warnings
                .push("Too many intersecting frames to cut every wall.".into());
        }
        let mut reusable: HashMap<Id, (Item, Vec<Part>)> = HashMap::new();
        let mut architecture = false;
        let mut cached = vec![];
        if let Some((before, old)) = previous
            && before.id == l.id
            && old.warnings.is_empty()
        {
            scene.models = old.models;
            architecture = !l.layers[0].hidden
                && !before.layers[0].hidden
                && scene.cuts == old.cuts
                && l.storey == before.storey
                && l.walls == before.walls
                && l.rooms == before.rooms;
            let mut placed: HashMap<_, _> = before.items.into_iter().map(|i| (i.id, i)).collect();
            for part in old.parts {
                if let Some((_, parts)) = reusable.get_mut(&part.id) {
                    parts.push(part);
                } else if let Some(i) = placed.remove(&part.id) {
                    reusable.insert(part.id, (i, vec![part]));
                } else if architecture {
                    cached.push(part)
                }
            }
        }
        if scene.models.prepare(p, l) {
            reusable.retain(|_, (item, _)| item.model.is_none());
            architecture &= l.fittings().next().is_none();
        }
        if architecture {
            scene.parts = cached;
        }
        if !architecture && !l.layers[0].hidden {
            for room in &l.rooms {
                architecture::floor(&mut scene, room, l, links)
            }
            for stair in links.iter().filter(|f| f.upper == level && !f.measured()) {
                if let Some(item) = p.levels[stair.lower].item(stair.item) {
                    structure::guard(&mut scene, stair, item);
                }
            }
            let runs = l
                .rooms
                .iter()
                .any(|r| !r.wall_finishes.is_empty())
                .then(|| l.wall_runs());
            for wall in &l.walls {
                let spans = runs
                    .as_ref()
                    .and_then(|runs| runs.get(&wall.id))
                    .map_or(&[][..], Vec::as_slice);
                architecture::wall(&mut scene, wall, l, spans)
            }
        }
        if !l.layers[1].hidden {
            let build = |i: &&Item| {
                let loaded = scene.models.get(i);
                let result = if let Some(Ok(data)) = loaded
                    && i.cabinet().is_none()
                {
                    (imports::parts(i, data, Role::Solid, Vec3::ONE), None)
                } else {
                    let (part, warning) = furnishings::build(i, p, loaded, false);
                    (part.components(i), warning)
                };
                (i.id, result)
            };
            let pending: Vec<_> = l
                .items
                .iter()
                .filter(|i| reusable.get(&i.id).is_none_or(|(old, _)| old != *i))
                .collect();
            let built: Vec<_> = if pending.len() < 8 {
                pending.iter().map(build).collect()
            } else {
                pending.par_iter().map(build).collect()
            };
            let mut changed: HashMap<_, _> = built.into_iter().collect();
            for i in &l.items {
                let part = if let Some((part, warning)) = changed.remove(&i.id) {
                    if let Some(w) = warning {
                        scene.warnings.push(w)
                    }
                    part
                } else {
                    reusable.remove(&i.id).expect("unchanged item").1
                };
                lamps::append(&mut scene.lights, i, &part);
                scene.parts.extend(part);
            }
        }
        scene.parts.retain(|p| !p.vertices.is_empty());
        scene
    }
    pub fn all_levels(p: &Project) -> Self {
        Self::levels_relative_to(p, 0.)
    }
    /// Build in a selected floor's coordinate frame. Keeping nearby geometry
    /// close to the camera also retains precision when elevations are large.
    pub(crate) fn levels_relative_to(p: &Project, base_mm: f64) -> Self {
        let visible = p.for_display();
        let p = visible.as_ref();
        let mut scene = Self::default();
        let links = p.stairways();
        for index in 0..p.levels.len() {
            let s = Self::storey(p, index, &links, base_mm);
            scene.cuts.append(s.cuts);
            scene.parts.extend(s.parts);
            scene.lights.extend(s.lights);
            scene.warnings.extend(s.warnings);
        }
        scene
    }
    pub(crate) fn storey(p: &Project, index: usize, links: &[Stairway], base_mm: f64) -> Self {
        let mut s = Self::update_with_links(p, index, None, links);
        let dy = (p.levels[index].elevation - base_mm) as f32 / 1000.;
        for part in &mut s.parts {
            for v in &mut part.vertices {
                v.position.y += dy
            }
        }
        for light in &mut s.lights {
            light.position.y += dy
        }
        s
    }
    /// Scan a placed model already decoded for this scene. Library
    /// imports measure the original mesh before display simplification.
    pub fn measure_stairs(&self, item: &Item) -> Option<Box<TreadSeries>> {
        let data = self.models.get(item)?.as_ref().ok()?;
        TreadSeries::read(item, data)
    }
    pub fn through_cuts(&self) -> &ThroughCuts {
        &self.cuts
    }
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(Part::triangle_count).sum()
    }
}
pub fn xyz(p: Point, h: f64) -> Vec3 {
    vec3(p.x as f32, h as f32, p.y as f32) * 0.001
}
pub fn on_plan(p: Vec3) -> Point {
    pt(p.x as f64, p.z as f64) * 1000.
}
pub fn shade(c: Paint, amount: f32) -> Paint {
    c.map(|v| (v as f32 * amount).round().clamp(0., 255.) as u8)
}
pub fn tint(c: Paint, b: Paint, k: f32) -> Paint {
    std::array::from_fn(|i| (c[i] as f32 * (1. - k) + b[i] as f32 * k) as u8)
}
pub fn linear(c: Paint) -> [f32; 4] {
    let [r, g, b] = c.map(|x| {
        let v = x as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.]
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CameraPose {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shot {
    pub pose: CameraPose,
    pub cutaway: bool,
}

/// Standing height in millimetres. Keep the original 1.60 m walking lens
/// and the articulated figure in proportion when the visitor is resized.
pub const VISITOR_HEIGHT: f64 = 1740.;
pub const MIN_VISITOR_HEIGHT: f64 = 500.;
pub const MAX_VISITOR_HEIGHT: f64 = 2500.;
pub fn eye_height(height: f64) -> f64 {
    height * 1600. / VISITOR_HEIGHT
}

impl CameraPose {
    pub fn raised(mut self, mm: f64) -> Self {
        let rise = mm as f32 * 0.001;
        self.eye.y += rise;
        self.target.y += rise;
        self
    }
    pub fn valid(self) -> bool {
        self.eye.is_finite()
            && self.target.is_finite()
            && self.eye.abs().max_element() <= 1e6
            && self.target.abs().max_element() <= 1e6
            && (0.01..3.13).contains(&self.fov)
            && (self.target - self.eye).cross(Vec3::Y).length() > 1e-5
    }
    pub fn orbit(l: &Level, aspect: f32, yaw: f32, pitch: f32, zoom: f32, shift: Point) -> Self {
        let (a, b) = l.bounds();
        // A furniture study has no room or ceiling. Centre its actual
        // volume so even a short piece is visible at the initial zoom.
        if l.walls.is_empty()
            && l.rooms.is_empty()
            && l.blueprint.is_none()
            && !l.items.is_empty()
            && l.items.iter().all(furniture::Design::is_assembly)
        {
            let (bottom, top) = l
                .items
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), i| {
                    (lo.min(i.elevation), hi.max(i.elevation + i.height))
                });
            return Self::orbit_volume(
                [xyz(a, bottom), xyz(b, top)],
                aspect,
                yaw,
                pitch,
                zoom,
                shift,
                true,
            );
        }
        let top = l
            .items
            .iter()
            .map(|i| i.elevation + i.height)
            .chain(l.walls.iter().map(|w| w.height.max(w.end_height)))
            .fold(2700., f64::max);
        Self::orbit_volume(
            [xyz(a, -150.), xyz(b, top)],
            aspect,
            yaw,
            pitch,
            zoom,
            shift,
            false,
        )
    }
    pub fn building(
        p: &Project,
        aspect: f32,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        shift: Point,
    ) -> Self {
        if let [l] = p.levels.as_slice() {
            return Self::orbit(l, aspect, yaw, pitch, zoom, shift).raised(l.elevation);
        }
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for l in &p.levels {
            let (a, b) = l.bounds();
            let top = l
                .items
                .iter()
                .map(|i| i.elevation + i.height)
                .chain(l.walls.iter().map(|w| w.height.max(w.end_height)))
                .fold(2700., f64::max);
            low = low.min(xyz(a, l.elevation - 150.));
            high = high.max(xyz(b, l.elevation + top));
        }
        Self::orbit_volume([low, high], aspect, yaw, pitch, zoom, shift, false)
    }
    fn orbit_volume(
        [low, high]: [Vec3; 2],
        aspect: f32,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        shift: Point,
        close: bool,
    ) -> Self {
        let size = (high - low).max(Vec3::splat(if close { 0.08 } else { 1. }));
        let target = (low + high) * 0.5 + xyz(shift, if close { 0. } else { -425. });
        let dir = vec3(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        );
        let fov = 36_f32.to_radians();
        let tan = (fov / 2.).tan();
        let right = Vec3::Y.cross(dir).normalize_or_zero();
        let up = dir.cross(right);
        let mut distance = if close { 0.25_f32 } else { 2. };
        for x in [-size.x / 2., size.x / 2.] {
            for z in [-size.z / 2., size.z / 2.] {
                for y in [low.y - target.y, high.y - target.y] {
                    let corner = vec3(x, y, z);
                    distance = distance.max(
                        corner.dot(dir)
                            + (right.dot(corner).abs() / aspect.max(0.15))
                                .max(up.dot(corner).abs())
                                / tan,
                    );
                }
            }
        }
        Self {
            eye: target + dir * distance * 1.08 / zoom,
            target,
            fov,
        }
    }
    pub fn entrance(l: &Level) -> Self {
        let (p, yaw) = visit_start(l);
        Self::walk(p, yaw, -0.14, false, l)
    }
    pub fn walk(p: Point, yaw: f32, pitch: f32, third: bool, l: &Level) -> Self {
        Self::walk_with_height(p, yaw, pitch, third, l, VISITOR_HEIGHT)
    }
    pub fn walk_with_height(
        p: Point,
        yaw: f32,
        pitch: f32,
        third: bool,
        l: &Level,
        height: f64,
    ) -> Self {
        let dir = vec3(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        );
        let scale = (height / VISITOR_HEIGHT) as f32;
        let anchor = xyz(p, eye_height(height));
        let eye = if third {
            let back = vec3(-yaw.sin(), 0.235, yaw.cos());
            let mut q = anchor;
            for step in 1..=24 {
                let v = anchor + back * step as f32 * 0.1 * scale;
                let at = on_plan(v);
                let height = v.y as f64 * 1000.;
                if !l.layers[0].hidden
                    && l.walls.iter().any(|w| {
                        let (s, d) = w.project(at);
                        d < w.thickness / 2. + 75.
                            && height < w.height_at(s) + 75.
                            && !w.openings.iter().any(|o| {
                                o.kind != OpeningKind::Window
                                    && (s - o.offset).abs() + 75. < o.width / 2.
                                    && o.sill + o.height > height + 40.
                                    && o.sill < height - 40.
                            })
                    })
                    || !l.layers[1].hidden
                        && l.items.iter().any(|i| {
                            i.elevation < height + 70.
                                && i.elevation + i.height > height - 70.
                                && i.contains(at)
                        })
                {
                    break;
                }
                q = v
            }
            q
        } else {
            anchor
        };
        Self {
            eye,
            target: if third && eye.distance(anchor) > 1.05 * scale {
                anchor + (dir * 1.7 - Vec3::Y * 0.43) * scale
            } else {
                anchor + dir
            },
            fov: if third { 72_f32 } else { 67_f32 }.to_radians(),
        }
    }
    pub fn ray(self, ndc: Vec2, aspect: f32) -> Vec3 {
        let forward = (self.target - self.eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward);
        (forward + (right * ndc.x * aspect + up * ndc.y) * (self.fov * 0.5).tan())
            .normalize_or_zero()
    }
}

/// Reuse the authored mesh, including columns, stringers and gable ends.
/// Return unrotated metre coordinates for the placement height field.
pub(crate) fn structural_surface(i: &Item) -> Vec<Vertex> {
    let mut part = Part::new(i.id, &i.surface);
    let mut builder = Builder::new(&mut part, Vec3::ZERO, 0.);
    match i.kind.as_str() {
        "stairs" => structure::stairs(&mut builder, i),
        "roof" => roofs::roof(&mut builder, i),
        _ => {}
    }
    part.vertices
}

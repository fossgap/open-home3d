//! The originals stay in the archive. Instances share one decoded, normalised
//! model, rebuilt only when the set of imported contents or detail budget changes.
use super::*;
use crate::exchange::{ModelVertex, item_geometry};
use std::collections::HashSet;

pub(super) const MAX_DETAIL: usize = 40_000;

#[derive(Default, Debug)]
pub(super) struct Imports {
    pub detail: usize,
    entries: HashMap<String, Result<Vec<ModelVertex>>>,
}
impl Imports {
    pub fn prepare(&mut self, p: &Project, l: &Level) -> bool {
        let keys: HashMap<_, _> = l
            .items
            .iter()
            .filter(|_| !l.layers[1].hidden)
            .chain(l.fittings().filter(|_| !l.layers[0].hidden))
            .filter_map(|item| Some((item.model_key()?, item)))
            .collect();
        if keys.is_empty() {
            self.entries.clear();
            return false;
        }
        let count = p
            .levels
            .iter()
            .flat_map(|l| l.items.iter().chain(l.fittings()))
            .filter(|i| i.model.is_some() || i.photo_views.is_some())
            .count();
        let detail = (1_500_000 / count.max(1)).clamp(72, MAX_DETAIL);
        let changed = detail != self.detail;
        if changed {
            self.detail = detail;
            self.entries.clear()
        }
        self.entries.retain(|key, _| keys.contains_key(key));
        for (key, item) in keys {
            self.entries
                .entry(key)
                .or_insert_with(|| load(p, item, detail));
        }
        changed
    }
    pub fn get(&self, item: &Item) -> Option<&Result<Vec<ModelVertex>>> {
        self.entries.get(&item.model_key()?)
    }
}

pub(super) fn load(p: &Project, item: &Item, budget: usize) -> Result<Vec<ModelVertex>> {
    let vertices = if item.photo_views.is_some() {
        crate::exchange::photo_vertices(p, item)?
    } else {
        item_geometry(p, item)?.vertices
    };
    Ok(cluster(vertices, budget))
}

// Quantise positions, never colours or UVs. Use the cell centroid
// for coincident corners and remove zero-area or duplicate faces. Coarsen only dense
// meshes. The original source remains available for a higher-detail project.
pub(crate) fn cluster(data: Vec<ModelVertex>, budget: usize) -> Vec<ModelVertex> {
    if data.len() <= budget * 3 {
        return data;
    }
    let mut grid = ((budget as f32).sqrt() * 0.8).round().clamp(4., 144.);
    while grid >= 1. {
        let key = |v: &ModelVertex| {
            ((v.point + Vec3::new(0.5, 0., 0.5)) * grid)
                .round()
                .as_ivec3()
                .to_array()
        };
        let mut centers = HashMap::<_, (Vec3, u32)>::new();
        for v in &data {
            let cell = centers.entry(key(v)).or_default();
            cell.0 += v.point;
            cell.1 += 1;
        }
        let mut seen = HashSet::new();
        let mut output = Vec::with_capacity(budget * 3);
        for triangle in data.chunks_exact(3) {
            let mut ids = [key(&triangle[0]), key(&triangle[1]), key(&triangle[2])];
            if ids[0] == ids[1] || ids[0] == ids[2] || ids[1] == ids[2] {
                continue;
            }
            ids.sort_unstable();
            if !seen.insert(ids) {
                continue;
            }
            let [a, b, c] = [0, 1, 2].map(|idx| {
                let mut v = triangle[idx];
                let (sum, n) = centers[&key(&v)];
                v.point = sum / n as f32;
                v
            });
            if (b.point - a.point)
                .cross(c.point - a.point)
                .length_squared()
                > 1e-15
            {
                output.extend([a, b, c]);
            }
            if output.len() > budget * 3 {
                break;
            }
        }
        if !output.is_empty() && output.len() <= budget * 3 {
            return output;
        }
        grid = (grid * 0.72).floor();
    }
    // A disconnected or pathological input can collapse to a line. Keep a
    // distributed sample of valid original faces rather than returning nothing.
    let stride = (data.len() / 3).div_ceil(budget);
    data.chunks_exact(3)
        .filter(|t| {
            (t[1].point - t[0].point)
                .cross(t[2].point - t[0].point)
                .length_squared()
                > 1e-15
        })
        .step_by(stride)
        .flatten()
        .copied()
        .collect()
}

/// Thumbnails use one merged mesh. Full scenes keep the translucent triangles
/// apart from the opaque material, with the same object identity and UV atlas.
pub(super) fn append<'a>(b: &mut Builder<'a>, data: &[ModelVertex], size: Vec3) {
    let mirrored = size.x * size.z < 0.;
    let order = if mirrored { [0, 2, 1] } else { [0, 1, 2] };
    for tri in data.chunks_exact(3) {
        let paint = b.part.surface.color;
        let first = b.part.vertices.len();
        let [a, c, d] = order.map(|n| tri[n].point * size);
        b.tri(a, c, d, paint);
        for (dst, index) in b.part.vertices[first..].iter_mut().zip(order) {
            let src = &tri[index];
            if src.normal != Vec3::ZERO
                && let Some(n) = (src.normal / size).try_normalize()
            {
                dst.normal = b.rotation * n;
            }
            dst.diffuser = src.diffuser;
            dst.color =
                std::array::from_fn(|ch| ((src.color[ch] as u16 * paint[ch] as u16) / 255) as u8);
            if let Some(uv) = src.uv
                && b.part.surface.repeat.is_none()
            {
                dst.uv = uv
            }
        }
    }
}

/// Coincident vertices share the same world-space normal even at a
/// texture seam. Weight by triangle area after nonuniform resizing.
pub(super) fn smooth(part: &mut Part) {
    let key = |v: &Vertex| v.position.to_array().map(f32::to_bits);
    let mut normals = HashMap::<_, Vec3>::new();
    for tri in part.vertices.chunks_exact(3) {
        let normal = (tri[1].position - tri[0].position).cross(tri[2].position - tri[0].position);
        for v in tri {
            *normals.entry(key(v)).or_default() += normal;
        }
    }
    for v in &mut part.vertices {
        if let Some(n) = normals.get(&key(v)).and_then(|n| n.try_normalize())
            && n.dot(v.normal) > 0.
        {
            v.normal = n;
        }
    }
}

pub(super) fn parts(i: &Item, data: &[ModelVertex], role: Role, signs: Vec3) -> Vec<Part> {
    let center = xyz(i.pos, i.elevation);
    let yaw = i.angle.to_radians() as f32;
    let size = vec3(i.width as f32, i.height as f32, i.depth as f32) * 0.001 * signs;
    // Keep distinct optical responses without a separate mesh per material
    // name. Bound the number of GPU resources for pathological input.
    let mut keys = std::collections::BTreeMap::<_, Part>::new();
    // A user-added glow map works on models without authored emissive factors.
    // Where a model does specify them, keep its non-emissive regions dark.
    let use_map_colour = i.surface.map(MapChannel::Emissive).is_some()
        && !data.iter().any(|v| v.emission != Vec3::ZERO);
    let mut cursor = 0;
    while cursor < data.len() {
        let v = data[cursor];
        let mut end = cursor + 3;
        while end < data.len()
            && data[end].glass == v.glass
            && data[end].optics == v.optics
            && data[end].diffuser == v.diffuser
            && data[end].emission == v.emission
        {
            end += 3;
        }
        let response = i.surface.optics.or(v.optics);
        let mut key = (
            v.glass,
            response,
            v.diffuser,
            v.emission.to_array().map(f32::to_bits),
        );
        // Keep 64 exact responses, then group further values by broad ranges.
        if keys.len() >= 64 && !keys.contains_key(&key) {
            if keys.len() >= 128 {
                key.3 = [0; 3];
            }
            key.1 = key.1.map(|o| Optics {
                roughness: (o.roughness / 64) * 64 + 32,
                metallic: (o.metallic / 64) * 85,
            });
        }
        let part = keys.entry(key).or_insert_with(|| {
            let mut part = Part::new(i.id, &i.surface);
            part.role = if v.glass {
                part.surface.finish = Finish::Gloss;
                Role::Glass(role.exterior())
            } else {
                role
            };
            part.surface.optics = key.1;
            if !use_map_colour {
                part.emission = Vec3::from_array(key.3.map(f32::from_bits));
            }
            if v.diffuser
                && let Some(lamp) = i.lighting()
            {
                part.emission = lamp_radiance(lamp) * 1.7;
            }
            part
        });
        append(
            &mut Builder::new(part, center, yaw),
            &data[cursor..end],
            size,
        );
        cursor = end;
    }
    let mut parts: Vec<_> = keys
        .into_values()
        .filter(|p| !p.vertices.is_empty())
        .collect();
    if i.smooth_photo() {
        for p in &mut parts {
            smooth(p);
        }
    }
    parts
}

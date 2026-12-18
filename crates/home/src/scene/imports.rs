//! The originals stay in the archive. Instances share one decoded, normalised
//! model, rebuilt only when the set of imported contents or detail budget changes.
use super::*;
use crate::exchange::{ModelVertex, model_vertices};
use std::collections::HashSet;

pub(super) const MAX_DETAIL: usize = 40_000;

#[derive(Default, Debug)]
pub(super) struct Imports {
    pub detail: usize,
    entries: HashMap<String, Result<Vec<ModelVertex>>>,
}
impl Imports {
    pub fn prepare(&mut self, p: &Project, l: &Level) -> bool {
        let keys: HashSet<_> = l
            .items
            .iter()
            .filter_map(|item| item.model.as_deref())
            .collect();
        if keys.is_empty() || l.layers[1].hidden {
            self.entries.clear();
            return false;
        }
        let count = p
            .levels
            .iter()
            .flat_map(|l| &l.items)
            .filter(|i| i.model.is_some())
            .count();
        let detail = (1_500_000 / count.max(1)).clamp(72, MAX_DETAIL);
        let changed = detail != self.detail;
        if changed {
            self.detail = detail;
            self.entries.clear()
        }
        self.entries.retain(|key, _| keys.contains(key.as_str()));
        for key in keys {
            if !self.entries.contains_key(key) {
                self.entries.insert(key.to_owned(), load(p, key, detail));
            }
        }
        changed
    }
    pub fn get(&self, item: &Item) -> Option<&Result<Vec<ModelVertex>>> {
        self.entries.get(item.model.as_ref()?)
    }
}

pub(super) fn load(p: &Project, key: &str, budget: usize) -> Result<Vec<ModelVertex>> {
    let asset = p.assets.get(key).ok_or("Missing model")?;
    let vertices = model_vertices(asset)?;
    Ok(cluster(vertices, budget))
}

// Quantise positions, never colours or UVs. Use the cell centroid
// for coincident corners and remove zero-area or duplicate faces. Coarsen only dense
// meshes. The original source remains available for a higher-detail project.
fn cluster(data: Vec<ModelVertex>, budget: usize) -> Vec<ModelVertex> {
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

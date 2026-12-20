//! Native walkthrough submission. Keep static vertex data resident. When
//! many separate meshes share a pipeline and material, only their visible
//! indices need to be joined for a single draw.
use super::{Mat4, Vec2, Vec3, w};
use std::ops::Range;
use std::sync::Mutex;

pub(super) struct Frustum {
    planes: [(Vec3, f32); 5],
}
impl Frustum {
    /// Infinite projection with a near plane. A long wall or a thin table
    /// should not survive culling just because one dimension is large.
    pub fn new(view: Mat4, slope: Vec2, near: f32) -> Self {
        let basis = view.transpose();
        let right = basis.x_axis.truncate();
        let up = basis.y_axis.truncate();
        let forward = -basis.z_axis.truncate();
        Self {
            planes: [
                (forward, near),
                (forward * slope.x + right, 0.),
                (forward * slope.x - right, 0.),
                (forward * slope.y + up, 0.),
                (forward * slope.y - up, 0.),
            ],
        }
    }
    pub fn depth(&self, relative: Vec3, half: Vec3) -> Option<f32> {
        for &(plane, bound) in &self.planes {
            if relative.dot(plane) + half.dot(plane.abs()) < bound {
                return None;
            }
        }
        Some(relative.dot(self.planes[0].0))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Draw {
    pub mode: usize,
    pub texture: usize,
    pub contact: usize,
    pub depth: f32,
    pub range: Range<u32>,
}
impl Draw {
    fn stage(&self) -> u8 {
        match self.mode {
            4 => 0,
            5 => 1,
            0 => 2,
            1 if self.depth == f32::MAX => 5, // sky behind the floor
            1 => 3,
            3 => 4,
            _ => 6, // glass
        }
    }
    pub fn sort(list: &mut [Self]) {
        list.sort_unstable_by(|a, b| {
            let stage = a.stage().cmp(&b.stage());
            if a.mode == 2 && b.mode == 2 {
                return b.depth.total_cmp(&a.depth);
            }
            stage
                .then_with(|| (a.texture, a.contact).cmp(&(b.texture, b.contact)))
                .then_with(|| a.depth.total_cmp(&b.depth))
        })
    }
    fn matches(&self, other: &Self) -> bool {
        (self.mode, self.texture, self.contact) == (other.mode, other.texture, other.contact)
    }
}

/// Preserve triangle order, including for overlapping transparent meshes.
fn pack(list: &mut Vec<Draw>, source: &[u32], indices: &mut Vec<u32>) {
    indices.clear();
    let mut groups = 0;
    for i in 0..list.len() {
        let entry = &list[i];
        let first = indices.len() as u32;
        indices.extend_from_slice(&source[entry.range.start as usize..entry.range.end as usize]);
        if groups == 0 || !entry.matches(&list[groups - 1]) {
            list[groups] = entry.clone();
            list[groups].range.start = first;
            groups += 1;
        }
        list[groups - 1].range.end = indices.len() as u32;
    }
    list.truncate(groups);
}
pub(super) struct Stream {
    source: Vec<u32>,
    scratch: Mutex<Vec<u32>>,
    gpu: w::Buffer,
}
impl Stream {
    // At most 2 MiB per frame. Larger detailed scenes use the fixed index
    // buffer directly so bandwidth and per-frame allocation stay bounded.
    const MAX: usize = 512 * 1024;
    pub fn new(device: &w::Device, source: Vec<u32>) -> Option<Self> {
        if std::env::var("OH3D_BATCH").is_ok_and(|v| v == "0") {
            return None;
        }
        let gpu = device.create_buffer(&w::BufferDescriptor {
            label: Some("Walk material groups"),
            size: (source.len().min(Self::MAX) * 4) as u64,
            mapped_at_creation: false,
            usage: w::BufferUsages::INDEX | w::BufferUsages::COPY_DST,
        });
        Some(Self {
            source,
            scratch: Mutex::default(),
            gpu,
        })
    }
    pub fn submit(&self, list: &mut Vec<Draw>, queue: &w::Queue) -> Option<&w::Buffer> {
        if list.len() < 32 || list.iter().map(|d| d.range.len()).sum::<usize>() > Self::MAX {
            return None;
        }
        let mut indices = self.scratch.lock().unwrap();
        pack(list, &self.source, &mut indices);
        queue.write_buffer(&self.gpu, 0, bytemuck::cast_slice(&indices));
        Some(&self.gpu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cull_long_objects_behind_both_side_planes() {
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::X, Vec3::Y);
        let frustum = Frustum::new(view, Vec2::new(1., 0.5), 0.035);
        assert!(frustum.depth(Vec3::X, Vec3::splat(0.5)).is_some());
        assert!(frustum.depth(-Vec3::X, Vec3::splat(0.5)).is_none());
        for side in [-1., 1.] {
            assert!(
                frustum
                    .depth(Vec3::new(1., 0., side * 1.3), Vec3::new(0.1, 50., 0.1))
                    .is_none()
            );
            assert!(
                frustum
                    .depth(Vec3::new(1., side * 0.8, 0.), Vec3::new(0.1, 0.1, 50.))
                    .is_none()
            );
            assert!(
                frustum
                    .depth(Vec3::new(1., 0., side * 1.3), Vec3::new(0.45, 0.1, 0.1))
                    .is_some()
            );
        }
    }
    #[test]
    fn pack_shared_materials_in_depth_order_and_keep_glass_in_order() {
        let mut list = Vec::new();
        for (i, (mode, texture, depth)) in [
            (2, 8, 2.),
            (1, 1, f32::MAX),
            (4, 0, 7.),
            (3, 3, 9.),
            (4, 0, 3.),
            (2, 9, 10.),
            (2, 8, 12.),
        ]
        .into_iter()
        .enumerate()
        {
            let start = i as u32 * 3;
            list.push(Draw {
                mode,
                texture,
                depth,
                contact: 0,
                range: start..start + 3,
            });
        }
        Draw::sort(&mut list);
        let mut indices = vec![999];
        pack(&mut list, &(0..21).collect::<Vec<_>>(), &mut indices);
        assert_eq!(list.len(), 6);
        assert_eq!(list[0].range, 0..6);
        assert_eq!(list[2].depth, f32::MAX);
        assert_eq!(list[5].range, 18..21);
        assert_eq!(
            indices,
            [
                12, 13, 14, 6, 7, 8, 9, 10, 11, 3, 4, 5, 18, 19, 20, 15, 16, 17, 0, 1, 2
            ]
        );
    }
}

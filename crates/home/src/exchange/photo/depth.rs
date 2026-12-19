//! Intersect per-pixel distance measurements with the volume from silhouettes.
use super::{capture::Face, *};
mod stereo;

pub(super) const N: usize = 96;
pub(super) struct Field {
    view: PhotoView,
    opposite: bool,
    flip_u: bool,
    flip_v: bool,
    pub(super) values: Vec<u8>,
}
impl Field {
    pub(super) fn read(p: &Project, layer: &DepthLayer, face: &Face) -> Result<Self> {
        if !layer.valid() {
            return Err("Check the depth settings and brush marks.".into());
        }
        let [l, r, t, b] = face.bounds;
        let mut values = if let Some(source) = &layer.source {
            let asset = p.assets.get(source.image()).ok_or("Missing depth image.")?;
            let img = crate::exchange::decode_image(&asset.bytes)?;
            match source {
                DepthSource::Map { invert, .. } => {
                    let mut data = vec![0; N * N];
                    let coord = |i, a: f32, b: f32, n: u32| {
                        (((a + (i as f32 + 0.5) / N as f32 * (b - a)) * n as f32) as u32).min(n - 1)
                    };
                    for (i, value) in data.iter_mut().enumerate() {
                        let at = (
                            coord(i % N, l, r, img.width()),
                            coord(i / N, t, b, img.height()),
                        );
                        let [r, g, b, a] = img[at].0.map(u32::from);
                        if a > 0 {
                            let grey = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
                            *value = if *invert { grey } else { 255 - grey };
                        }
                    }
                    data
                }
                DepthSource::Stereo {
                    near,
                    far,
                    vertical,
                    ..
                } => {
                    // Work in the photographs' native direction. Apply the
                    // same axis reversal as the silhouette only at carving.
                    let mask = face.source_raster(N);
                    stereo::estimate(
                        &face.image,
                        &img,
                        face.bounds,
                        &mask.bits,
                        (*near, *far, *vertical),
                    )?
                }
            }
        } else {
            vec![0; N * N]
        };
        let extent = pt(face.image.width() as f64, face.image.height() as f64);
        let origin = pt(l as f64, t as f64) * extent;
        let size = pt((r - l) as f64, (b - t) as f64) * extent;
        for stroke in &layer.strokes {
            let value = (stroke.inset as f64 * 255. / 10_000.).round() as u8;
            brush_pixels(
                [N as u32, N as u32],
                extent,
                origin,
                size,
                stroke.radius,
                &stroke.points,
                |x, y| values[y as usize * N + x as usize] = value,
            );
        }
        Ok(Self {
            view: layer.view,
            opposite: layer.opposite ^ face.flip_u,
            flip_u: face.flip_u,
            flip_v: face.flip_v,
            values,
        })
    }

    /// The bitset runs west to east. Its rows run back to front from the
    /// bottom layer upwards. A far-plane measurement leaves one voxel.
    pub(super) fn carve(&self, n: usize, volume: &mut [u128]) {
        let sample = |i: usize, reverse: bool| {
            let j = ((2 * i + 1) * N) / (2 * n);
            if reverse { N - 1 - j } else { j }
        };
        for v in 0..n {
            for u in 0..n {
                let d = self.values[sample(v, self.flip_v) * N + sample(u, self.flip_u)] as usize;
                let cut = (d * (n - 1) + 127) / 255;
                if cut == 0 {
                    continue;
                }
                let first = if self.opposite { 0 } else { n - cut };
                let y = n - 1 - v;
                match self.view {
                    PhotoView::Front => {
                        for z in first..first + cut {
                            volume[y * n + z] &= !(1 << u);
                        }
                    }
                    PhotoView::Side => {
                        volume[y * n + n - 1 - u] &= !(((1u128 << cut) - 1) << first);
                    }
                    PhotoView::Top => {
                        for h in first..first + cut {
                            volume[h * n + v] &= !(1 << u);
                        }
                    }
                }
            }
        }
    }
}

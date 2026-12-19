use super::*;
use glam::{Vec2, Vec3, vec2};
use std::collections::VecDeque;

pub(super) struct Raster {
    pub(super) bits: Vec<u128>,
}
impl Raster {
    fn full(n: usize) -> Self {
        Self {
            bits: vec![(1u128 << n) - 1; n],
        }
    }
    // A small colour gutter around the outline prevents the background
    // bleeding onto exposed edges and into lower-resolution mip levels.
    fn nearest(&self) -> Vec<usize> {
        let n = self.bits.len();
        let mut nearest = vec![usize::MAX; n * n];
        let mut queue = VecDeque::new();
        for (i, p) in nearest.iter_mut().enumerate() {
            if self.bits[i / n] & (1 << (i % n)) != 0 {
                *p = i;
                queue.push_back(i);
            }
        }
        while let Some(k) = queue.pop_front() {
            let (x, y) = (k % n, k / n);
            for (u, v) in [
                (x + 1, y),
                (x.wrapping_sub(1), y),
                (x, y + 1),
                (x, y.wrapping_sub(1)),
            ] {
                if u < n && v < n && nearest[v * n + u] == usize::MAX {
                    nearest[v * n + u] = nearest[k];
                    queue.push_back(v * n + u);
                }
            }
        }
        nearest
    }
}
pub(super) struct Face {
    pub(super) image: RgbaImage,
    strips: Vec<[f32; 4]>,
    pub(super) bounds: [f32; 4],
    pub(super) flip_u: bool,
    pub(super) flip_v: bool,
}
impl Face {
    fn read(p: &Project, i: &Item, view: PhotoView) -> Result<Self> {
        let image = photo_image(p, i, view)?;
        let mask = i.mask(view).ok_or("Missing photo mask")?;
        if !mask.valid() {
            return Err("Check the outline and brush corrections.".into());
        }
        let strips = photo_strips(&image, mask);
        let bounds = strip_bounds(&strips).ok_or(match view {
            PhotoView::Front => "No front silhouette found.",
            PhotoView::Side => "No side silhouette found.",
            PhotoView::Top => "No top silhouette found.",
        })?;
        let reversed = i
            .photo_views
            .as_ref()
            .and_then(|v| v.source(view))
            .is_some_and(|s| s.reversed);
        Ok(Self {
            image,
            strips,
            bounds,
            flip_u: view == PhotoView::Side && reversed,
            flip_v: view == PhotoView::Top && reversed,
        })
    }
    fn raster(&self, n: usize) -> Raster {
        self.raster_at(n, self.flip_u, self.flip_v)
    }
    pub(super) fn source_raster(&self, n: usize) -> Raster {
        self.raster_at(n, false, false)
    }
    fn raster_at(&self, n: usize, flip_u: bool, flip_v: bool) -> Raster {
        let [l, r, t, b] = self.bounds;
        let mut bits = vec![0u128; n];
        let from = |a: f32| ((a * n as f32 - 0.5).ceil() as usize).min(n);
        for &[x0, x1, y0, y1] in &self.strips {
            let (a, bx) = (from((x0 - l) / (r - l)), from((x1 - l) / (r - l)));
            let (c, d) = (from((y0 - t) / (b - t)), from((y1 - t) / (b - t)));
            let word = ((1u128 << (bx - a)) - 1) << if flip_u { n - bx } else { a };
            for row in c..d {
                bits[if flip_v { n - 1 - row } else { row }] |= word;
            }
        }
        Raster { bits }
    }
    fn bake(&self, atlas: &mut RgbaImage, x: u32, y: u32, side: u32) -> Result<()> {
        let [l, r, t, b] = self.bounds;
        let n = 96usize;
        let nearest = self.raster(n).nearest();
        let axes = |a: u32| {
            (((a as f32 + 0.5) / side as f32 - PADDING) / (1. - 2. * PADDING)).clamp(0., 1.)
        };
        let at = |f: f32| ((f * n as f32) as usize).min(n - 1);
        let px = |f: f32, size: u32| ((size as f32 * f) as u32).min(size - 1);
        for row in 0..side {
            for col in 0..side {
                let (mut u, mut v) = (axes(col), axes(row));
                let k = at(v) * n + at(u);
                let j = nearest[k];
                if j == usize::MAX {
                    return Err("The outline is too thin to texture.".into());
                }
                if j != k {
                    u = (j % n) as f32 / n as f32 + 0.5 / n as f32;
                    v = (j / n) as f32 / n as f32 + 0.5 / n as f32;
                }
                let inset = 0.5 / n as f32;
                u = u.clamp(inset, 1. - inset);
                v = v.clamp(inset, 1. - inset);
                if self.flip_u {
                    u = 1. - u
                }
                if self.flip_v {
                    v = 1. - v
                }
                let at = (
                    px(l + (r - l) * u, self.image.width()),
                    px(t + (b - t) * v, self.image.height()),
                );
                let mut color = self.image[at];
                color[3] = 255;
                atlas[(x + col, y + row)] = color;
            }
        }
        Ok(())
    }
}

const PADDING: f32 = 1. / 128.;

/// These three orthographic views share the user's measured bounding box.
/// A missing view contributes no constraint to the volume.
pub(super) struct Capture {
    front: Face,
    side: Option<Face>,
    top: Option<Face>,
    pub(super) depths: Vec<depth::Field>,
    pub(super) smooth: bool,
}
impl Capture {
    fn read(p: &Project, i: &Item) -> Result<Self> {
        let views = i
            .photo_views
            .as_ref()
            .ok_or("Add a side or top photo first.")?;
        let read = |view| Face::read(p, i, view);
        let mut capture = Self {
            front: read(PhotoView::Front)?,
            side: views
                .side
                .as_ref()
                .map(|_| read(PhotoView::Side))
                .transpose()?,
            top: views
                .top
                .as_ref()
                .map(|_| read(PhotoView::Top))
                .transpose()?,
            depths: vec![],
            smooth: views.smooth,
        };
        for layer in &views.depths {
            let face = match layer.view {
                PhotoView::Front => Some(&capture.front),
                PhotoView::Side => capture.side.as_ref(),
                PhotoView::Top => capture.top.as_ref(),
            }
            .ok_or("Add the matching colour photo first.")?;
            capture.depths.push(depth::Field::read(p, layer, face)?);
        }
        Ok(capture)
    }
    pub(super) fn rasters(&self, n: usize) -> [Raster; 3] {
        [Some(&self.front), self.side.as_ref(), self.top.as_ref()]
            .map(|view| view.map_or_else(|| Raster::full(n), |f| f.raster(n)))
    }
    pub(super) fn uv(&self, axis: usize, mut p: Vec3, positive: bool, n: usize) -> Vec2 {
        // With no matching camera for a wall of the extrusion, project a
        // narrow band *inside* the solid. A boundary pixel can be paper.
        if (axis == 0 && self.side.is_none()) || (axis == 1 && self.top.is_none()) {
            let inward = if positive { -1. } else { 1. };
            p[axis] += inward * (0.6 + 0.35 * p.z) / n as f32;
        }
        let (offset, st) = match axis {
            0 if self.side.is_some() => (Vec2::X, vec2(1. - p.z, 1. - p.y)),
            1 if self.top.is_some() => (Vec2::Y, vec2(p.x, p.z)),
            _ => (Vec2::ZERO, vec2(p.x, 1. - p.y)),
        };
        (offset + Vec2::splat(PADDING) + st * (1. - 2. * PADDING)) * 0.5
    }
    fn texture(&self, tile: u32) -> Result<RgbaImage> {
        let mut atlas = RgbaImage::new(2 * tile, 2 * tile);
        self.front.bake(&mut atlas, 0, 0, tile)?;
        if let Some(side) = &self.side {
            side.bake(&mut atlas, tile, 0, tile)?;
        }
        if let Some(top) = &self.top {
            top.bake(&mut atlas, 0, tile, tile)?;
        }
        Ok(atlas)
    }
}
pub fn photo_image(p: &Project, i: &Item, view: PhotoView) -> Result<RgbaImage> {
    let key = i.photo_key(view).ok_or("Missing source image")?;
    crate::exchange::decode_image(&p.assets.get(key).ok_or("Missing source image")?.bytes)
}
pub(crate) fn photo_vertices(p: &Project, i: &Item) -> Result<Vec<ModelVertex>> {
    hull::model(&Capture::read(p, i)?)
}
/// Measured distances aligned with the visible, uncropped photograph.
/// A value of 255 represents the full bracket between the two planes.
pub struct DepthOverlay {
    pub view: PhotoView,
    pub opposite: bool,
    pub bounds: [f32; 4],
    pub values: Vec<u8>,
    pub mask: Vec<u128>,
}
pub(crate) fn photo_preview(
    p: &Project,
    i: &Item,
    overlays: &mut Vec<DepthOverlay>,
) -> Result<(Vec<ModelVertex>, RgbaImage)> {
    let capture = Capture::read(p, i)?;
    let result = (hull::model(&capture)?, capture.texture(192)?);
    let views = i.photo_views.as_ref().unwrap();
    for (layer, field) in views.depths.iter().zip(capture.depths) {
        let face = match layer.view {
            PhotoView::Front => &capture.front,
            PhotoView::Side => capture.side.as_ref().unwrap(),
            PhotoView::Top => capture.top.as_ref().unwrap(),
        };
        overlays.push(DepthOverlay {
            view: layer.view,
            opposite: layer.opposite,
            bounds: face.bounds,
            mask: face.source_raster(depth::N).bits,
            values: field.values,
        });
    }
    Ok(result)
}
/// Save one shared colour map for all renderers. Only the editable project
/// retains the individual input photographs and their mask coordinates.
pub fn bake_photos(p: &mut Project, i: &mut Item) -> Result<()> {
    if i.photo_views.is_none() {
        return Ok(());
    }
    if !i.valid() {
        return Err("Check the measured furniture dimensions and outlines.".into());
    }
    let capture = Capture::read(p, i)?;
    hull::model(&capture)?;
    let bytes = crate::exchange::png(&capture.texture(768)?)?;
    let key = p.asset(
        bytes,
        "Furniture photo atlas".into(),
        "image/png",
        "Derived from the source photographs",
        "See source photographs",
    )?;
    i.surface.texture = Some(key);
    Ok(())
}

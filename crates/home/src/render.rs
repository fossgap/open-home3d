use crate::scene::*;
use glam::{Vec2, Vec3, vec2};
use image::{Rgba, RgbaImage};
/// Orthographic catalogue thumbnails are rasterised once from the same real triangles
/// that go into the room. No remote catalogue or prebaked previews are required.
pub fn thumbnail(part: &Part, w: u32, h: u32, plan: bool) -> RgbaImage {
    thumbnail_textured(part, w, h, plan, None)
}
pub fn thumbnail_textured(
    part: &Part,
    w: u32,
    h: u32,
    plan: bool,
    texture: Option<&RgbaImage>,
) -> RgbaImage {
    let view = (!plan).then(|| Vec3::new(0.61, 0.61, 1.).normalize());
    raster(part, w, h, texture, view, false)
}

/// The photo editor orbits around an immutable preview. Moving the camera
/// requires only rasterisation, never image decoding or mesh reconstruction.
pub struct PhotoPreview {
    part: Part,
    image: RgbaImage,
    overlays: Vec<crate::exchange::DepthOverlay>,
    relief: bool,
}
impl PhotoPreview {
    pub fn new(p: &crate::Project, source: &crate::Item) -> crate::Result<Self> {
        let mut i = source.clone();
        i.pos = crate::Point::ZERO;
        i.angle = 0.;
        i.elevation = 0.;
        if i.photo_views.is_some() {
            let mut overlays = vec![];
            let (part, atlas) = preview_with_depth(&i, p, &mut overlays)?;
            Ok(Self {
                part,
                image: atlas,
                overlays,
                relief: false,
            })
        } else {
            let image = if i.model.is_some() && i.surface.texture.is_none() {
                RgbaImage::from_pixel(1, 1, Rgba([255; 4]))
            } else {
                image_for(p, &i.surface).ok_or("Missing source image")?
            };
            let (part, warning) = furniture_mesh(&i, p);
            if let Some(error) = warning {
                return Err(error);
            }
            Ok(Self {
                part,
                image,
                overlays: vec![],
                relief: crate::furniture::Design::is_assembly(&i),
            })
        }
    }
    pub fn depth(
        &self,
        view: crate::PhotoView,
        opposite: bool,
    ) -> Option<&crate::exchange::DepthOverlay> {
        self.overlays
            .iter()
            .find(|d| d.view == view && d.opposite == opposite)
    }
    pub fn picture(&self, yaw: f32, pitch: f32) -> RgbaImage {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.clamp(-1.54, 1.54).sin_cos();
        raster(
            &self.part,
            440,
            292,
            Some(&self.image),
            Some(Vec3::new(sy * cp, sp, cy * cp)),
            self.relief,
        )
    }
}
/// Reorient a small in-memory mesh while reviewing the import. The
/// original triangles are used when the user confirms the dimensions.
pub struct ModelPreview {
    vertices: Vec<crate::exchange::ModelVertex>,
    part: Part,
}
impl ModelPreview {
    pub fn new(source: &crate::exchange::ModelImport) -> Self {
        Self {
            vertices: cluster(source.vertices.clone(), 20_000),
            part: Part::new(0, &crate::Surface::new([255; 3], crate::Finish::Matte)),
        }
    }
    pub fn picture(
        &mut self,
        source: &crate::exchange::ModelImport,
        size: [f64; 3],
        up: crate::exchange::ModelUp,
        yaw: f32,
        pitch: f32,
    ) -> RgbaImage {
        let d = Vec3::new(size[0] as f32, size[2] as f32, size[1] as f32);
        let unit = d / d.max_element().max(0.1);
        let axes = up.axes();
        self.part.vertices.clear();
        for tri in self.vertices.chunks_exact(3) {
            let face = (tri[1].point - tri[0].point).cross(tri[2].point - tri[0].point);
            for v in tri {
                let n = if v.normal == Vec3::ZERO {
                    face
                } else {
                    v.normal
                };
                self.part.vertices.push(Vertex {
                    position: (axes * (v.point - Vec3::Y * 0.5)) * unit,
                    normal: ((axes * n) / unit).normalize_or_zero(),
                    color: v.color,
                    uv: v.uv.unwrap_or(Vec2::ZERO),
                    diffuser: false,
                });
            }
        }
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.clamp(-1.54, 1.54).sin_cos();
        raster(
            &self.part,
            448,
            244,
            source.texture.as_ref(),
            Some(Vec3::new(sy * cp, sp, cy * cp)),
            false,
        )
    }
}
fn raster(
    part: &Part,
    w: u32,
    h: u32,
    texture: Option<&RgbaImage>,
    view: Option<Vec3>,
    relief: bool,
) -> RgbaImage {
    let mut image = RgbaImage::new(w, h);
    let mut depth = vec![-f32::INFINITY; (w * h) as usize];
    let plan = view.is_none();
    let view = view.unwrap_or(Vec3::Y);
    let light = if relief {
        Vec3::new(-0.38, 0.86, 0.67)
    } else {
        Vec3::new(-0.3, 1., 0.35)
    }
    .normalize();
    let right = if plan {
        Vec3::X
    } else {
        Vec3::Y.cross(view).normalize()
    };
    let up = view.cross(right);
    let xy = |p: Vec3| vec2(p.dot(right), -p.dot(up));
    let (a, b) = part.vertices.iter().map(|v| xy(v.position)).fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    let size = vec2(w as f32, h as f32);
    let scale =
        (size / (b - a).max(Vec2::splat(1e-5))).min_element() * if plan { 1. } else { 0.87 };
    let project = |v: &Vertex| {
        (
            (xy(v.position) - (a + b) * 0.5) * scale + size * 0.5,
            v.position.dot(view),
        )
    };
    for tri in part.vertices.chunks_exact(3) {
        let [(a, z0), (b, z1), (c, z2)] = [0, 1, 2].map(|i| project(&tri[i]));
        let area = (b - a).perp_dot(c - a);
        if area.abs() < 0.00001 {
            continue;
        }
        let min = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
        let max = a.max(b).max(c).ceil().min(size).as_uvec2();
        let colors = [0, 1, 2].map(|idx| {
            let n = tri[idx].normal;
            let color = shade(tri[idx].color, 0.58 + 0.48 * n.dot(light).abs().max(0.));
            if plan {
                tint(color, [255; 3], 0.13)
            } else {
                color
            }
        });
        let varied = colors[0] != colors[1] || colors[0] != colors[2];
        for y in min.y..max.y {
            for x in min.x..max.x {
                let d = vec2(x as f32 + 0.5, y as f32 + 0.5) - a;
                let u = d.perp_dot(c - a) / area;
                let v = (b - a).perp_dot(d) / area;
                if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
                    let z = z0 * (1. - u - v) + z1 * u + z2 * v;
                    let index = (y * w + x) as usize;
                    if z > depth[index] {
                        let color = if varied {
                            std::array::from_fn(|i| {
                                (colors[0][i] as f32 * (1. - u - v)
                                    + colors[1][i] as f32 * u
                                    + colors[2][i] as f32 * v)
                                    .round() as u8
                            })
                        } else {
                            colors[0]
                        };
                        let [r, g, b] = if let Some(source) = texture {
                            let uv = tri[0].uv * (1. - u - v) + tri[1].uv * u + tri[2].uv * v;
                            let tx = (uv.x.rem_euclid(1.) * source.width() as f32) as u32
                                % source.width();
                            let ty = (uv.y.rem_euclid(1.) * source.height() as f32) as u32
                                % source.height();
                            let px = source[(tx, ty)];
                            std::array::from_fn(|i| (color[i] as u16 * px[i] as u16 / 255) as u8)
                        } else {
                            color
                        };
                        depth[index] = z;
                        image[(x, y)] = Rgba([r, g, b, 255])
                    }
                }
            }
        }
    }
    if relief {
        shade_recesses(&mut image, &depth, scale);
    } else if plan {
        // The pale ceramic of a bath or basin can almost match the floor.
        // Trace the silhouette and recesses on the high side of depth steps.
        // This keeps the contour inside the item's exact footprint.
        let radius = (w.max(h) / 55).clamp(1, 4) as i32;
        for (x, y, px) in image.enumerate_pixels_mut() {
            if px[3] == 0 {
                continue;
            }
            let i = (y * w + x) as usize;
            let mut contour = 0.0f32;
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let xx = x as i32 + dx * radius;
                let yy = y as i32 + dy * radius;
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    contour = 1.;
                    break;
                }
                let near = depth[(yy as u32 * w + xx as u32) as usize];
                if !near.is_finite() {
                    contour = 1.;
                    break;
                }
                if depth[i] - near > 0.06 {
                    contour = 0.64;
                }
            }
            if contour > 0. {
                let [r, g, b, _] = px.0;
                let light = (r as f32 + g as f32 + b as f32) / 765.;
                let [r, g, b] = tint([r, g, b], [29, 47, 63], contour * (0.14 + 0.38 * light));
                *px = Rgba([r, g, b, 255]);
            }
        }
    }
    image
}

/// Approximate ambient occlusion for the small assembly viewer. Opposite
/// samples cancel on sloping, flat faces. Deep recesses lose light without
/// baking shadows into the materials, model exports or room lighting.
fn shade_recesses(image: &mut RgbaImage, depth: &[f32], scale: f32) {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let pairs: [(i32, i32); 8] = [
        (2, 0),
        (2, 2),
        (6, 0),
        (5, 5),
        (12, 0),
        (9, 9),
        (20, 0),
        (14, 14),
    ];
    for (x, y, px) in image.enumerate_pixels_mut() {
        if px[3] == 0 {
            continue;
        }
        let (x, y) = (x as i32, y as i32);
        let i = (y * w + x) as usize;
        let mut blocked = 0.;
        for (u, v) in pairs {
            let factor = scale / ((u * u + v * v) as f32).sqrt();
            for (dx, dy) in [(u, v), (-v, u)] {
                if x < dx.abs() || x + dx.abs() >= w || y < dy || y + dy >= h {
                    continue;
                }
                let offset = (dy * w + dx) as usize;
                let slope = |j: usize| ((depth[j] - depth[i]) * factor).clamp(-1., 1.);
                blocked += (slope(i - offset) + slope(i + offset)).max(0.);
            }
        }
        let light = 1. - (blocked * 0.036).min(0.82);
        for c in &mut px.0[..3] {
            *c = (*c as f32 * light).round() as u8;
        }
    }
}

mod filter;
mod media;
mod trace;
pub use media::*;

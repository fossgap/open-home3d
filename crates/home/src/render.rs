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
    let mut image = RgbaImage::new(w, h);
    let mut depth = vec![-f32::INFINITY; (w * h) as usize];
    let view = if plan {
        Vec3::Y
    } else {
        Vec3::new(0.61, 0.61, 1.).normalize()
    };
    let light = Vec3::new(-0.3, 1., 0.35).normalize();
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
        let n = tri[0].normal;
        let colors = [0, 1, 2].map(|idx| {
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
    image
}

mod media;
mod trace;
pub use media::*;

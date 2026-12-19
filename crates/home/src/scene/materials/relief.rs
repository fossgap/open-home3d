//! Tangent-space detail for the built-in finishes. Heights are in texels at
//! the pattern's native scale. Derivatives wrap over the repeat boundary.
use super::*;

pub fn normal_map(surface: &Surface) -> Option<&'static RgbaImage> {
    let finish = surface.finish;
    if surface.texture.is_some() || !finish.textured() {
        return None;
    }
    static CACHE: [OnceLock<RgbaImage>; Finish::ALL.len()] =
        [const { OnceLock::new() }; Finish::ALL.len()];
    Some(CACHE[finish as usize].get_or_init(|| generate(finish)))
}

fn elevation(f: Finish, x: u32, y: u32, value: f32) -> f32 {
    use Finish::*;
    let speck = noise(x, y) - 0.5;
    let grain = (value - 216.) / 64.;
    let ridge = |d: f32| {
        let v = d.clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    match f {
        Tile => {
            let d =
                |n: u32| (((n % 256) as f32 - 1.5).abs() - 0.6).min((256 - n % 256) as f32 + 0.9);
            ridge(d(x).min(d(y)) / 3.2) * 0.9 + speck * 0.018
        }
        Brick | Slate | Mosaic | Marble | Terrazzo | Subway => {
            let [cols, rows] = f.tiles().unwrap();
            let (_, _, gap) = grout(x, y, rows, cols, matches!(f, Brick | Subway | Slate));
            let (width, depth, rough) = match f {
                Brick => (4.6, 2.4, 0.38),
                Slate => (3.4, 1.25, 0.27),
                Mosaic => (1.7, 0.72, 0.07),
                Subway => (6., 1.9, 0.028),
                Marble => (2.1, 0.42, 0.014),
                _ => (2.5, 0.6, 0.055),
            };
            // Polished veins and terrazzo chips are flush with the surface.
            ridge((gap - 0.18) / width) * depth
                + rough * speck
                + if f == Slate { grain * 0.32 } else { 0. }
        }
        Oak | Bamboo | Walnut => {
            let plank = if f == Bamboo { 16 } else { 64 };
            let seam = |at: u32, span: u32| (at % span).min(span - at % span) as f32;
            let mut distance = seam(y, plank);
            if f == Oak {
                distance = distance.min(seam(x + y / 64 * 197, N));
            }
            let relief = match f {
                Oak => 0.48,
                Walnut => 0.36,
                _ => 0.23,
            };
            ridge(distance / 1.65) * relief + grain.clamp(-0.45, 0.65) * 0.14 + speck * 0.022
        }
        Herringbone | Parquet => {
            if value < 150. {
                -0.5
            } else {
                grain * 0.19
            }
        }
        Linen => {
            let a = (x % 4) as f32;
            let b = (y % 4) as f32;
            let (warp, weft) = if (x / 4 + y / 4).is_multiple_of(2) {
                (a, b)
            } else {
                (b, a)
            };
            0.14 - 0.10 * (warp - 1.5).abs() - 0.055 * (weft - 1.5).abs() + speck * 0.19
        }
        Stone => grain * 0.8,
        Concrete => grain * 0.54 + speck * 0.12,
        Plaster => speck * 0.085,
        Carpet => grain * 0.64 + speck * 0.09,
        Velvet => grain * 0.38,
        Leather => grain * 0.63 + speck * 0.065,
        Cork => grain * 0.82,
        Rattan => grain * 0.63,
        Steel | Brass | Copper => grain * 0.22 + noise(x / 80, y) * 0.042,
        Shingle => grain * 1.14,
        Wallpaper => grain * 0.15,
        Matte | Metal | Gloss => 0.,
    }
}

fn generate(finish: Finish) -> RgbaImage {
    let input = pattern(finish).unwrap();
    let heights: Vec<_> = input
        .enumerate_pixels()
        .map(|(x, y, p)| elevation(finish, x, y, p[0] as f32))
        .collect();
    let h = |x: u32, y: u32| heights[((x % N) + (y % N) * N) as usize];
    RgbaImage::from_fn(N, N, |x, y| {
        let du = (h(x + N - 1, y) - h(x + 1, y)) * 0.5;
        let dv = (h(x, y + N - 1) - h(x, y + 1)) * 0.5;
        let n = vec3(du, dv, 1.).normalize();
        let [r, g, b] = n.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
        Rgba([r, g, b, 255])
    })
}

/// Tangent and bitangent handedness in the actual UV chart, including mirrored
/// faces. Degenerate UVs retain a well-defined orthogonal basis.
pub fn tangent(triangle: &[Vertex], n: Vec3) -> [f32; 4] {
    let first = triangle[0];
    let u = triangle[1].position - first.position;
    let v = triangle[2].position - first.position;
    let s = triangle[1].uv - first.uv;
    let t = triangle[2].uv - first.uv;
    tangent_frame(u, v, s, t, n).0
}

pub(crate) fn tangent_frame(u: Vec3, v: Vec3, s: Vec2, t: Vec2, n: Vec3) -> ([f32; 4], bool) {
    let area = s.perp_dot(t);
    let tangent = (u * t.y - v * s.y) * area.signum();
    let axis = tangent - n * tangent.dot(n);
    let valid = area.abs() > 1e-12 && axis.length_squared() > 1e-18;
    let right = if valid {
        axis.normalize()
    } else if n.length_squared() > 0.5 {
        n.normalize().any_orthonormal_vector()
    } else {
        Vec3::X
    };
    let sign = if u.cross(v).dot(n) * area < 0. {
        -1.
    } else {
        1.
    };
    ([right.x, right.y, right.z, sign], valid)
}

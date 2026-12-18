//! A continuous distant horizon, shared by walkthroughs and offline renders.
//! This is an environment map, separate from the user's editable geometry.
use super::*;
use image::RgbaImage;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

const W: u32 = 2048;
const H: u32 = W / 2;

fn random(x: i32, y: i32) -> f32 {
    let n = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x7f4a7c15);
    let z = (n ^ (n >> 15)).wrapping_mul(0x85ebca6b);
    ((z ^ (z >> 16)) & 65535) as f32 / 65535.
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Continuous value noise. Each octave wraps around a full revolution.
fn field(u: f32, v: f32, period: i32) -> f32 {
    let x = u * period as f32;
    let (a, b) = (x.floor() as i32, v.floor() as i32);
    let (tx, ty) = (smooth(x - x.floor()), smooth(v - v.floor()));
    let pair = |j| {
        random(a.rem_euclid(period), j) * (1. - tx) + random((a + 1).rem_euclid(period), j) * tx
    };
    pair(b) * (1. - ty) + pair(b + 1) * ty
}

fn daylight(u: f32, height: f32) -> Vec3 {
    let y = height;
    if y > 0.15 {
        let sky = vec3(251., 249., 231.).lerp(vec3(101., 169., 218.), (y * 1.6).min(1.).sqrt());
        if y > 0.86 {
            return sky;
        }
        let cloud = field(u, y * 7. + 8., 13) * 0.54
            + field(u, y * 20., 37) * 0.29
            + field(u, y * 57., 122) * 0.11
            + field(u, y * 144., 315) * 0.06;
        let mix =
            smooth((cloud - 0.51) * 4.) * 0.85 * smooth((0.86 - y) * 5.) * smooth((y - 0.15) * 12.);
        return sky.lerp(vec3(251., 251., 245.), mix);
    }
    if y < -0.15 {
        return vec3(161., 182., 115.).lerp(vec3(125., 153., 98.), smooth(-y - 0.15));
    }
    let grain = field(u, y * 290., 1430);
    let spots = field(u, y * 92., 510) * 0.6 + grain * 0.4;
    let grass =
        vec3(161., 182., 115.) + Vec3::splat(smooth((y + 0.15) * 16.) * (spots - 0.3) * 39.);
    let hedge = -0.08 + field(u, 4., 28) * 0.044;
    if y < hedge {
        return grass;
    }
    // Rolling layers at different scales. Higher ridges are cooler and hazier.
    let ridge =
        0.024 + field(u, 21., 12) * 0.091 + field(u, 31., 49) * 0.027 + field(u, 8., 200) * 0.008;
    let sky = vec3(251., 249., 231.).lerp(vec3(101., 169., 218.), (y.max(0.) * 1.6).sqrt());
    let mut color = sky.lerp(
        vec3(166., 193., 198.) + Vec3::splat((spots - 0.5) * 7.),
        smooth((ridge - y) * 260.),
    );
    let hill = 0.012 + field(u, 2., 17) * 0.06 + field(u, 1., 82) * 0.02 + grain * 0.005;
    color = color.lerp(
        vec3(122., 161., 158.) + Vec3::splat((spots - 0.5) * 16.),
        smooth((hill - y) * 340.),
    );
    let woods = field(u, 47., 21) * 0.048 + field(u, 13., 96) * 0.021 + spots * 0.015 - 0.037;
    let greens =
        vec3(83., 122., 93.).lerp(vec3(179., 196., 116.), smooth(spots + (y - woods) * 3.));
    color = color.lerp(greens, smooth((woods - y) * 560.));
    let near = field(u, 3., 30) * 0.064 + field(u, 14., 112) * 0.042 + spots * 0.026 - 0.08;
    let leaf = vec3(63., 104., 74.).lerp(vec3(156., 183., 93.), smooth(spots + (y - near) * 5.));
    color.lerp(leaf, smooth((near - y) * 480.))
}

fn paint_rows(bytes: &mut [u8], start: usize) {
    for (offset, row) in bytes.chunks_exact_mut(W as usize * 4).enumerate() {
        let elevation = (((start + offset) as f32 + 0.5) / H as f32 * PI).cos();
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            let c = daylight((x as f32 + 0.5) / W as f32, elevation);
            pixel[..3].copy_from_slice(&c.to_array().map(|n| n.round() as u8));
            pixel[3] = 255;
        }
    }
}

pub fn scenery() -> &'static RgbaImage {
    static SKY: OnceLock<RgbaImage> = OnceLock::new();
    SKY.get_or_init(|| {
        // Several render workers can arrive here on their first sky ray.
        // Never enqueue work on their Rayon pool while holding the OnceLock:
        // a worker could steal another ray and wait on its own initializer.
        let mut bytes = vec![0u8; (W * H * 4) as usize];
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let rows = (H as usize).div_ceil(workers);
        std::thread::scope(|scope| {
            let mut chunks = bytes.chunks_mut(rows * W as usize * 4).enumerate();
            let (_, first) = chunks.next().unwrap();
            for (index, chunk) in chunks {
                scope.spawn(move || paint_rows(chunk, index * rows));
            }
            paint_rows(first, 0);
        });
        RgbaImage::from_raw(W, H, bytes).unwrap()
    })
}

pub fn sky_tint(sun: Vec3) -> Vec3 {
    let day = (sun.y * 5. + 0.08).clamp(0., 1.);
    let warm = vec3(1., 0.56, 0.36).lerp(Vec3::ONE, smooth(sun.y * 3.));
    vec3(0.012, 0.028, 0.09).lerp(warm, day)
}

pub fn sky_color(ray: Vec3, sun: Vec3) -> Vec3 {
    let u = ray.x.atan2(-ray.z) / TAU + 0.5;
    let v = ray.y.clamp(-1., 1.).acos() / PI;
    let px = scenery()[(
        (u * W as f32) as u32 % W,
        ((v * H as f32) as u32).min(H - 1),
    )];
    let [r, g, b, _] = linear([px[0], px[1], px[2]]);
    let sun_glow = ray.dot(sun).max(0.).powi(180) * 1.6 * (sun.y * 15.).clamp(0., 1.);
    sky_tint(sun) * (vec3(r, g, b) + vec3(1., 0.78, 0.52) * sun_glow)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizon_wraps_and_dims_after_sunset() {
        for y in [-0.8, -0.05, 0., 0.09, 0.25, 1.] {
            assert!(daylight(0., y).distance(daylight(1., y)) < 0.0001);
        }
        let sky = sky_color(Vec3::Y, (Vec3::X + Vec3::Y).normalize());
        let grass = sky_color(-Vec3::Y, Vec3::Y);
        assert!(sky.z > sky.x && grass.y > grass.z);
        assert!(sky_color(Vec3::Z, Vec3::Y).length() > sky_color(Vec3::Z, -Vec3::Y).length() * 4.);
    }
}

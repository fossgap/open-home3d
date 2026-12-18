use super::*;
use image::{Rgba, RgbaImage};
pub fn pattern(finish: Finish) -> Option<RgbaImage> {
    if matches!(finish, Finish::Matte | Finish::Gloss | Finish::Metal) {
        return None;
    }
    let noise = |x: u32, y: u32| {
        let mut h = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        ((h ^ (h >> 15)) & 255) as f32 / 255.
    };
    Some(RgbaImage::from_fn(512, 512, |x, y| {
        let v = match finish {
            Finish::Oak => {
                let row = y / 64;
                let offset = (x + (row * 197) % 512) % 512;
                let flow = y as f32 + 2. * (x as f32 * 0.0245 + row as f32).sin();
                let grain = (flow * 1.9 + (flow * 0.32).sin() * 3.).sin();
                if y % 64 == 0 || offset == 0 {
                    157.
                } else {
                    226. + noise(row, 2) * 19. + grain * 5. + noise(x / 7, y) * 6.
                }
            }
            Finish::Tile => {
                if x % 256 < 4 || y % 256 < 4 {
                    182.
                } else {
                    243. + noise(x / 256, y / 256) * 10. + noise(x, y) * 2.
                }
            }
            Finish::Linen => 225. + ((x + y) % 3) as f32 * 6. + noise(x, y) * 18.,
            Finish::Stone => 205. + noise(x / 3, y / 4) * 24. + noise(x, y) * 23.,
            _ => 255.,
        } as u8;
        Rgba([v, v, v, 255])
    }))
}
pub fn image_for(p: &Project, surface: &Surface) -> Option<RgbaImage> {
    if let Some(key) = &surface.texture {
        return crate::exchange::decode_image(&p.assets.get(key)?.bytes).ok();
    }
    pattern(surface.finish)
}

use super::*;
mod relief;
use image::{Rgba, RgbaImage};
pub(crate) use relief::tangent_frame;
pub use relief::{normal_map, tangent};
use std::sync::OnceLock;

// Pattern coordinates wrap at 512 texels. Keep patterns neutral so a single
// chosen colour can tint the same material in a plan, render and glTF asset.
const N: u32 = crate::coverings::TEXELS;
fn noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    ((h ^ (h >> 15)) & 255) as f32 / 255.
}
fn grout(x: u32, y: u32, rows: u32, cols: u32, shift: bool) -> (u32, u32, f32) {
    let sy = (y as f32 + 0.5) * rows as f32 / N as f32;
    let j = sy as u32;
    let sx = (x as f32 + 0.5) * cols as f32 / N as f32 + if shift && j % 2 == 1 { 0.5 } else { 0. };
    let d = |(t, n): (f32, u32)| t.fract().min(1. - t.fract()) * N as f32 / n as f32;
    (sx as u32 % cols, j, d((sx, cols)).min(d((sy, rows))))
}
fn parquet(x: u32, y: u32, herringbone: bool) -> f32 {
    let (a, b) = (x / 32, y / 32);
    let stripe = (a + 16 - b) % 8;
    let horizontal = if herringbone {
        stripe < 4
    } else {
        (a / 4 + b / 4) % 2 == 0
    };
    let (x, y) = if horizontal { (x, y) } else { (y, x) };
    let u = if herringbone {
        (if horizontal { stripe } else { 7 - stripe }) * 32 + x % 32
    } else {
        x % 128
    };
    let v = y % 32;
    if v == 0 || u == 0 {
        return 128.;
    }
    let group = noise((x + N - u) % N, y / 32);
    let f = (v as f32 * 1.6 + (u as f32 * 0.06).sin() * 1.7 + group * 5.).sin();
    196. + 45. * group + 7. * f + noise(x / 7, y) * 6.
}
fn sample(finish: Finish, x: u32, y: u32) -> Rgba<u8> {
    use Finish::*;
    let px = x as f32;
    let py = y as f32;
    let q = std::f32::consts::TAU / N as f32;
    let u = px * q;
    let v = py * q;
    let sp = noise(x, y);
    let value = match finish {
        Oak => {
            const COURSE: u32 = N / crate::coverings::COURSES;
            let row = y / COURSE;
            let offset = (x + Surface::plank_offset(row)) % N;
            let sw = noise(row, 2);
            let across = (y % COURSE) as f32 - 24. - sw * 21.;
            let along = (offset as f32 - 76. - noise(row, 8) * 330.) / 5.5;
            let knot = (along * along + across * across).sqrt();
            let distortion = (1. - knot / 34.).max(0.).powi(2);
            let flow = py
                + 3.2 * (u * 2. + row as f32).sin()
                + (u * 5. + 2.4 * sw).cos()
                + across * distortion * 1.8;
            let ring = flow * 0.49 + (flow * 0.18 + u).sin() + 0.36 * (flow * 1.2).sin();
            let grain = (flow * 2.4 + (flow * 0.32).sin() * 4.).sin();
            let pores = (noise(x / 9, y) - 0.77).max(0.) * 71.;
            if y.is_multiple_of(COURSE) || offset == 0 {
                142.
            } else {
                222. + sw * 25. + grain * 6. + ring.sin() * 4. - ring.cos().max(0.).powi(8) * 12.
                    + sp * 6.
                    - pores
                    - distortion * (12. + (knot * 1.55).cos() * 15.)
                    - (1. - knot / 5.).max(0.) * 72.
            }
        }
        Bamboo | Walnut => {
            let bamboo = finish == Bamboo;
            let size = if bamboo { 16 } else { 64 };
            let row = y / size;
            let shade = noise(19, row);
            let flow = (v * 8. + (3. * u + shade).sin() * 0.8).sin() * 1.3 + (u * 2.).cos() * 2.;
            let rings = (py * 1.47 + flow * if bamboo { 0.1 } else { 1.7 }).cos();
            let knot = (u * 3. + (v * 4.).sin() * 0.52 + shade)
                .cos()
                .max(0.)
                .powi(35);
            if y.is_multiple_of(size) {
                154.
            } else if bamboo {
                (219. + 22. * shade) + rings * 4. + noise(x / 32, y) * 8. - knot * 19.
            } else {
                210. + 24. * shade + 18. * rings + noise(x / 8, y) * 9. - knot * 18.
            }
        }
        Herringbone | Parquet => parquet(x, y, finish == Herringbone),
        Tile => {
            if x % 256 < 4 || y % 256 < 4 {
                182.
            } else {
                243. + noise(x / 256, y / 256) * 10. + sp * 2.
            }
        }
        Linen => {
            let strand = if (x / 4 + y / 4).is_multiple_of(2) {
                x
            } else {
                y
            };
            let dye = noise(x / 5, 39) + noise(52, y / 6);
            213. + (1.5 - (strand as f32 % 4. - 1.5).abs()) * 14. + sp * 17. + dye * 11.
        }
        Stone => 205. + noise(x / 3, y / 4) * 24. + sp * 23.,
        Brick | Slate | Subway | Mosaic | Marble | Terrazzo => {
            let [cols, rows] = finish.tiles().unwrap();
            let (i, j, gap) = grout(x, y, rows, cols, matches!(finish, Brick | Subway | Slate));
            let sw = noise(i, j);
            let grain = noise(x / 4, y / 5);
            let veins = (u * 3.
                + v * 2.
                + 1.45 * (u + v * 2.).cos()
                + 0.7 * (v * 7. + u * 4.).cos()
                + 0.18 * (v * 15. + u * 26.).sin()
                + 0.06 * sp)
                .sin()
                .abs();
            let chip = |size: u32| {
                let a = x / size;
                let b = y / size;
                let dx = (x % size) as f32 / size as f32 - 0.31 - noise(a, b) * 0.35;
                let dy = (y % size) as f32 / size as f32 - 0.31 - noise(b, a) * 0.35;
                let shape = noise(a + 8, b);
                if (dx + dy * (shape - 0.5)).abs() + dy.abs() * (0.6 + shape) < 0.17 + shape * 0.17
                {
                    noise(a + 5, b + 9) * 137. - 110.
                } else {
                    0.
                }
            };
            let edge = match finish {
                Brick => 2.35,
                Mosaic => 0.95,
                Slate => 1.9,
                _ => 1.15,
            };
            if gap < edge {
                match finish {
                    Brick => 247. - sp * 14.,
                    Slate => 116. + sp * 16.,
                    _ => 159. + sp * 14.,
                }
            } else {
                let base = match finish {
                    Brick => 170. + sw * 52. + sp * 16. + grain * 15.,
                    Slate => 180. + sw * 38. + (veins * 3.).sin() * 8. + grain * 9. + sp * 14.,
                    Subway => 247. + sw * 7. - (7. - gap).max(0.) * 4.,
                    Mosaic => 190. + sw * 61. + sp * 4.,
                    Marble => {
                        245. - (1. - veins).powi(22) * 75. - (1. - veins).powi(4) * 17. + sp * 7.
                    }
                    _ => 232. + chip(16) + chip(8) * 0.67 + chip(4) * 0.4 + sp * 12.,
                };
                base - (edge + 1.6 - gap).max(0.) * 8.
            }
        }
        Concrete | Plaster => {
            let cloud = (v * 3. + (u * 4.).sin()).sin() * (u * 5. + v).cos() * 6.
                + (v * 13. + u * 8.).cos() * 3.;
            let pit = (noise(x / 3, y / 3) - 0.965).max(0.) * 1300.;
            if finish == Plaster {
                237. + sp * 16. + cloud * 0.31
            } else {
                224. + cloud + sp * 17. + noise(x / 8, y / 8) * 6. - pit
            }
        }
        Carpet => {
            192. + sp * 45.
                + (v * 64. + noise(x / 5, y) * 1.3).sin() * 14.
                + noise(x / 3, y / 3) * 8.
        }
        Velvet => {
            222. + sp * 22. + noise(x / 8, y / 24) * 9. - (u * 8. + (v * 3.).sin() * 3.).cos() * 5.
        }
        Leather => {
            let grain = ((u * 43. + (39. * v).sin() * 1.5).sin()
                + (v * 60. + (33. * u).sin() * 1.2).sin())
            .abs();
            219. + grain * 10. + sp * 13. - (1. - grain.min(1.)).powi(9) * 38.
        }
        Cork => {
            175. + sp * 20. + noise(x / 9, y / 10) * 35. + noise(x / 3, y / 2) * 20.
                - (noise(x / 5, y / 7) - 0.86).max(0.) * 280.
        }
        Rattan => {
            let (x, y) = if (x / 16 + y / 16).is_multiple_of(2) {
                (x, y)
            } else {
                (y, x)
            };
            let l = (y % 16) as f32;
            let v = (x % 16) as f32;
            if l < 2. {
                118.
            } else {
                219. + sp * 13. + (v * 0.2).sin() * 24. - (l - 8.).abs() * 2.9
            }
        }
        Steel | Brass | Copper => {
            let coarse = match finish {
                Steel => 18.,
                Copper => 10.,
                _ => 6.,
            };
            246. + sp * 7. - noise(x / 65, y) * coarse
        }
        Shingle => {
            let row = y / 64;
            let dx = (x + row * 32) % 64;
            let dy = y % 64;
            if dx < 2 || dy < 3 {
                112.
            } else {
                173. + noise((x + row * 32) / 64, row) * 24. + dy as f32 * 0.65 + sp * 14.
            }
        }
        Wallpaper => {
            let row = y / 128;
            let ax = ((x + row * 64) % 128) as f32 - 64.;
            let ay = (y % 128) as f32 - 64.;
            let stem = ax - (ay * 0.077).sin() * 8.;
            let leaf =
                ((ax.abs() - 17.) * 0.048).powi(2) + ((ay + ax.abs() * 0.71 - 12.) * 0.11).powi(2);
            if stem.abs() < 1.45 || leaf < 1. || ax * ax + (ay + 37.).powi(2) < 60. {
                165. + sp * 12.
            } else {
                245. + sp * 7.
            }
        }
        Matte | Metal | Gloss => 255.,
    }
    .clamp(0., 255.) as u8;
    Rgba([value, value, value, 255])
}

pub fn pattern(finish: Finish) -> Option<RgbaImage> {
    if !finish.textured() {
        return None;
    }
    static CACHE: [OnceLock<RgbaImage>; Finish::ALL.len()] =
        [const { OnceLock::new() }; Finish::ALL.len()];
    let map = CACHE[finish as usize]
        .get_or_init(|| RgbaImage::from_fn(N, N, |x, y| sample(finish, x, y)));
    Some(map.clone())
}

/// The inspector samples the same pattern as the renderer without computing
/// a full-resolution texture for every row of a freshly opened menu.
pub fn finish_preview(finish: Finish) -> RgbaImage {
    RgbaImage::from_fn(64, 64, |x, y| {
        let mut sum = 0u32;
        for dy in [0, 2, 4, 6] {
            for dx in [0, 2, 4, 6] {
                sum += sample(finish, x * 8 + dx, y * 8 + dy)[0] as u32;
            }
        }
        let v = (sum / 16) as u8;
        Rgba([v, v, v, 255])
    })
}

pub fn image_for(p: &Project, surface: &Surface) -> Option<RgbaImage> {
    if let Some(key) = &surface.texture {
        return crate::exchange::decode_image(&p.assets.get(key)?.bytes).ok();
    }
    pattern(surface.finish)
}

/// Give the two transfer functions separate cache entries even when the
/// same PNG is intentionally reused as visible paint and a linear map.
pub fn map_key(surface: &Surface, channel: MapChannel) -> Option<String> {
    if let Some(key) = surface.map(channel) {
        Some(format!("{channel:?}:{key}"))
    } else if channel == MapChannel::Normal && surface.has_relief() {
        Some(format!("Relief:{:?}", surface.finish))
    } else {
        None
    }
}
pub fn map_image(p: &Project, surface: &Surface, channel: MapChannel) -> Option<RgbaImage> {
    if let Some(key) = surface.map(channel) {
        return crate::exchange::decode_image(&p.assets.get(key)?.bytes).ok();
    }
    if channel == MapChannel::Normal {
        return normal_map(surface).cloned();
    }
    None
}

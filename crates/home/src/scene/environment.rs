//! A project may choose a built-in horizon or a local 2:1 panorama. Separate
//! display and irradiance maps retain sky contrast in an HDR source even when
//! highlights in the visible view have rolled off to white.
use super::*;
use image::{
    ImageFormat, ImageReader, Limits, RgbaImage,
    imageops::{FilterType, resize},
};
use std::{
    io::Cursor,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

pub struct EnvironmentMap {
    pub display: RgbaImage,
    pub(crate) radiance: RgbaImage,
}
const W: u32 = 2048;
const H: u32 = W / 2;
const LW: u32 = 256;
const LH: u32 = LW / 2;

fn luma(rgb: Vec3) -> f32 {
    rgb.dot(vec3(0.2126, 0.7152, 0.0722))
}

fn tonemap(value: f32) -> u8 {
    // Smooth shoulder with a little room above diffuse white.
    let x = value.max(0.);
    let mapped = x * (1. + x * 0.015) / (1. + x);
    ((1.055 * mapped.min(1.).powf(1. / 2.4) - 0.055).max(0.) * 255.).round() as u8
}
fn normalisation(image: &image::Rgb32FImage) -> f32 {
    // Use scene midtones near the horizon so a small sun or the nadir
    // of a tripod does not dominate the exposure.
    let mut mid = Vec::with_capacity(4096);
    let half = image.height() / 2;
    for y in (half - half / 4..half + half / 4).step_by((half as usize / 64).max(1)) {
        for x in (0..image.width()).step_by((image.width() as usize / 128).max(1)) {
            mid.push(luma(Vec3::from_array(image[(x, y)].0)))
        }
    }
    let half = mid.len() / 2;
    let (_, median, _) = mid.select_nth_unstable_by(half, f32::total_cmp);
    0.5 / median.max(1e-8)
}

fn lighting(mut sample: impl FnMut(u32, u32) -> Vec3) -> RgbaImage {
    // Integrate small solid angles in linear colour. The directional sun
    // has its own visibility test. Suppress isolated hot spots in this map.
    let mut values = Vec::with_capacity((LW * LH) as usize);
    let mut total = 0.;
    let mut weight = 0.;
    for y in 0..LH {
        let w = ((y as f32 + 0.5) * std::f32::consts::PI / LH as f32).sin();
        for x in 0..LW {
            let mut average = Vec3::ZERO;
            for dy in [1, 3, 5, 7] {
                for dx in [1, 3, 5, 7] {
                    average += sample(8 * x + dx, 8 * y + dy).clamp(Vec3::ZERO, Vec3::splat(1.6));
                }
            }
            average /= 16.;
            total += w * luma(average);
            weight += w;
            values.push(average);
        }
    }
    let mean = (total / weight).max(0.1);
    let mut out = RgbaImage::new(LW, LH);
    for (px, rgb) in out.pixels_mut().zip(values) {
        let value = rgb / mean * 0.56 + Vec3::splat(0.44);
        // Linear relative energy. 128 means the unmodified sky model.
        let [r, g, b] = (value * 128.).round().to_array().map(|n| n as u8);
        px.0 = [r, g, b, 255];
    }
    out
}

fn decode(data: &[u8]) -> Result<(EnvironmentMap, &'static str)> {
    let source = || {
        ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(storage::err)
    };
    let mime = match source()?.format() {
        Some(ImageFormat::Hdr) => "image/vnd.radiance",
        Some(ImageFormat::Png) => "image/png",
        Some(ImageFormat::Jpeg) => "image/jpeg",
        Some(ImageFormat::WebP) => "image/webp",
        _ => return Err("Use a Radiance HDR, PNG, JPEG or WebP panorama.".into()),
    };
    let (w, h) = source()?.into_dimensions().map_err(storage::err)?;
    let hdr = mime == "image/vnd.radiance";
    if !(64..=8192).contains(&w) || w as u64 != 2 * h as u64 || hdr && w > 4096 {
        return Err("Choose a 2:1 panorama between 64 and 8192 pixels wide. HDR images can be up to 4096 pixels wide.".into());
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(200_000_000);
    let mut input = source()?;
    input.limits(limits);
    let image = input.decode().map_err(storage::err)?;
    let (display, radiance) = if hdr {
        let mut raw = image.into_rgb32f();
        let mut gain = normalisation(&raw);
        if raw.dimensions() != (W, H) {
            // imageops clamps floats to 0..1. Retain four stops of headroom
            // during filtering instead of clipping the brightest sky values.
            for c in raw.as_mut() as &mut [f32] {
                *c = (*c * gain * 0.0625).clamp(0., 1.);
            }
            raw = resize(&raw, W, H, FilterType::Triangle);
            gain = 16.;
        }
        let sample = |x, y| Vec3::from_array(raw[(x, y)].0) * gain;
        let display = RgbaImage::from_fn(W, H, |x, y| {
            let [r, g, b] = sample(x, y).to_array().map(tonemap);
            image::Rgba([r, g, b, 255])
        });
        (display, lighting(sample))
    } else {
        let mut display = image.into_rgba8();
        if display.dimensions() != (W, H) {
            display = resize(&display, W, H, FilterType::Triangle);
        }
        for p in display.pixels_mut() {
            p.0[3] = 255;
        }
        let radiance = lighting(|x, y| {
            let [r, g, b, _] = display[(x, y)].0;
            let [r, g, b, _] = linear([r, g, b]);
            vec3(r, g, b)
        });
        (display, radiance)
    };
    Ok((EnvironmentMap { display, radiance }, mime))
}

// Cache one custom panorama in addition to the two built-ins. Keep decoding
// outside the lock. A running export holds its own Arc across document changes.
type Cached = Option<(String, Arc<EnvironmentMap>)>;
static LAST: Mutex<Cached> = Mutex::new(None);
pub fn environment(p: &Project) -> Result<Arc<EnvironmentMap>> {
    static HILLS: OnceLock<Arc<EnvironmentMap>> = OnceLock::new();
    static MEADOW: OnceLock<Result<Arc<EnvironmentMap>>> = OnceLock::new();
    match &p.sun.horizon.source {
        Landscape::Hills => Ok(HILLS
            .get_or_init(|| {
                Arc::new(EnvironmentMap {
                    display: scenery().clone(),
                    radiance: RgbaImage::from_pixel(LW, LH, image::Rgba([128, 128, 128, 255])),
                })
            })
            .clone()),
        Landscape::Meadow => MEADOW
            .get_or_init(|| {
                let bytes = include_bytes!("../../../../assets/environments/meadow_2k.hdr");
                Ok(Arc::new(decode(bytes)?.0))
            })
            .clone(),
        Landscape::Image(key) => {
            let asset = p
                .assets
                .get(key)
                .ok_or("Missing panorama in this project.")?;
            if let Some((saved, map)) = &*LAST.lock().unwrap()
                && saved == key
            {
                return Ok(map.clone());
            }
            let map = Arc::new(decode(&asset.bytes)?.0);
            *LAST.lock().unwrap() = Some((key.clone(), map.clone()));
            Ok(map)
        }
    }
}

pub fn load_panorama(p: &mut Project, path: &Path) -> Result<()> {
    let bytes = storage::read_bytes(path, storage::ASSET_LIMIT)?;
    let (map, mime) = decode(&bytes)?;
    let key = p.asset(bytes, exchange::asset_name(path), mime, "Owner", "Private")?;
    *LAST.lock().unwrap() = Some((key.clone(), Arc::new(map)));
    p.sun.horizon.source = Landscape::Image(key);
    Ok(())
}

impl EnvironmentMap {
    /// Bake the viewing adjustments for recipients of a self-contained tour.
    /// The original source image and its metadata stay with the editor.
    pub fn prepared<'a>(&'a self, h: &Horizon) -> std::borrow::Cow<'a, RgbaImage> {
        if h.turn == 0 && h.exposure == 0 {
            return std::borrow::Cow::Borrowed(&self.display);
        }
        let mut out = self.display.clone();
        let stride = out.width() as usize * 4;
        let shift = (h.turn as f32 * W as f32 / 360.).round() as i32;
        let shift = shift.rem_euclid(W as i32) as usize * 4;
        let scale = h.gain().powf(1. / 2.2);
        let lut: [u8; 256] = std::array::from_fn(|i| (i as f32 * scale).round() as u8);
        for row in out.as_mut().chunks_exact_mut(stride) {
            if shift != 0 {
                row.rotate_right(shift);
            }
            if h.exposure != 0 {
                for pixel in row.chunks_exact_mut(4) {
                    for channel in &mut pixel[..3] {
                        *channel = lut[*channel as usize];
                    }
                }
            }
        }
        std::borrow::Cow::Owned(out)
    }
}

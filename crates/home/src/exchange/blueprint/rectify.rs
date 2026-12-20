//! Inverse map a photographed rectangle. Store the source and four handles so
//! applying the correction again never resamples a previously resampled image.
use super::decode_raster;
use crate::*;
use image::{Rgba, RgbaImage};

pub const PAGE_CORNERS: [Point; 4] = [Point::ZERO, Point::X, Point::ONE, Point::Y];

pub fn page_corners_valid(corners: [Point; 4]) -> bool {
    (0..4).all(|i| {
        let p = corners[i];
        let q = corners[(i + 1) % 4];
        let r = corners[(i + 2) % 4];
        p.is_finite()
            && p.min_element() >= 0.0
            && p.max_element() <= 1.0
            && (q - p).perp_dot(r - q) > 0.00001
    })
}

impl PageCorrection {
    pub(crate) fn valid(&self) -> bool {
        page_corners_valid(self.corners)
            && (10.0..=1e6).contains(&self.width)
            && (0.025..=40.).contains(&self.aspect)
    }
}

impl Blueprint {
    pub fn uncorrected(&self) -> &str {
        self.correction.as_ref().map_or(&self.asset, |c| &c.source)
    }
}

fn drawing(p: &Project, index: usize) -> Result<&Blueprint> {
    let floor = p.levels.get(index).ok_or("Unknown floor")?;
    if floor.layers[3].locked {
        return Err("Unlock the tracing layer first".into());
    }
    floor
        .blueprint
        .as_ref()
        .ok_or_else(|| "Load a blueprint before tracing".into())
}

pub fn restore_blueprint(p: &mut Project, index: usize) -> Result<()> {
    let mut b = drawing(p, index)?.clone();
    if let Some(c) = b.correction.take() {
        b.asset = c.source;
        b.width = c.width;
        p.levels[index].blueprint = Some(b);
    }
    Ok(())
}

pub fn rectify_blueprint(
    p: &mut Project,
    index: usize,
    corners: [Point; 4],
    size: Point,
) -> Result<()> {
    let mut b = drawing(p, index)?.clone();
    if !page_corners_valid(corners) {
        return Err("Place four separate corners clockwise, starting at top left.".into());
    }
    let aspect = size.x / size.y;
    if !size.is_finite()
        || size.min_element() < 10.
        || size.max_element() > 1e6
        || !(0.025..=40.0).contains(&aspect)
    {
        return Err(
            "Use spans of 10 to 1000000 mm and an aspect ratio between 1:40 and 40:1.".into(),
        );
    }
    let source = b.uncorrected().to_owned();
    let data = p
        .assets
        .get(&source)
        .ok_or("Missing blueprint image")?
        .clone();
    let original = decode_raster(&data.bytes, 8192)?;
    let pixels = pt(original.width() as f64, original.height() as f64);
    let [a, bx, c, d] = corners.map(|p| p * pixels);
    let span = pt(
        (a.distance(bx) + c.distance(d)) * 0.5,
        (bx.distance(c) + d.distance(a)) * 0.5,
    );
    if span.min_element() < 4. {
        return Err("The selected area is too small to correct.".into());
    }
    let (width, height) = resolution(span, aspect);
    let result = rectify_patch(&original, corners, width, height)?;
    let key = p.asset(
        super::super::png(&result)?,
        format!("{}.corrected.png", data.name),
        "image/png",
        &data.credit,
        &data.license,
    )?;
    let width = b.correction.as_ref().map_or(b.width, |c| c.width);
    b.correction = Some(Box::new(PageCorrection {
        source,
        corners,
        width,
        aspect,
    }));
    b.asset = key;
    b.width = size.x;
    p.levels[index].blueprint = Some(b);
    Ok(())
}

/// Homogeneous map from the unit square into a convex quadrilateral.
/// Used by measured drawings and by material samples from chat images.
pub(crate) fn rectify_patch(
    original: &RgbaImage,
    corners: [Point; 4],
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    if !page_corners_valid(corners) || original.width() == 0 || original.height() == 0 {
        return Err("Use four corners in [0,1] clockwise from top left.".into());
    }
    let pixels = pt(original.width() as f64, original.height() as f64);
    let [a, bx, c, d] = corners.map(|p| p * pixels);
    let u = bx - c;
    let v = d - c;
    let w = a - bx + c - d;
    let det = u.perp_dot(v);
    let g = w.perp_dot(v) / det;
    let h = u.perp_dot(w) / det;
    let dx = (bx * (1. + g) - a) / width as f64;
    let dy = (d * (1. + h) - a) / height as f64;
    Ok(RgbaImage::from_fn(width, height, |x, y| {
        let x = x as f64 + 0.5;
        let y = y as f64 + 0.5;
        let point = (a + dx * x + dy * y) / (1. + g * x / width as f64 + h * y / height as f64);
        bilinear(
            original,
            (point - Point::splat(0.5)).clamp(Point::ZERO, pixels - Point::ONE),
        )
    }))
}

// Choose a nearby integer pixel size with the requested physical aspect.
// This avoids e.g. a one-pixel error over the entire height of a small scan.
fn resolution(span: Point, aspect: f64) -> (u32, u32) {
    let ratio = aspect.min(aspect.recip());
    let limit = (8_000_000. / ratio).sqrt().min(4096.).floor();
    let long = span.max_element().round().clamp(128., limit) as u32;
    let mut best = (long, 1);
    let mut error = f64::INFINITY;
    for x in (long - long / 8..=long).rev() {
        let y = (x as f64 * ratio).round().max(1.) as u32;
        let e = (y as f64 / x as f64 - ratio).abs();
        if e < error {
            error = e;
            best = (x, y);
            if e < 1e-8 {
                break;
            }
        }
    }
    if aspect >= 1. { best } else { (best.1, best.0) }
}

fn bilinear(image: &RgbaImage, p: Point) -> Rgba<u8> {
    let x = p.x as u32;
    let y = p.y as u32;
    let x1 = (x + 1).min(image.width() - 1);
    let y1 = (y + 1).min(image.height() - 1);
    let a = p.x.fract() as f32;
    let b = p.y.fract() as f32;
    let mut pixel = [0f32; 4];
    // Interpolate premultiplied colours. Hidden ink must stay invisible.
    for (point, weight) in [
        ((x, y), (1. - a) * (1. - b)),
        ((x1, y), a * (1. - b)),
        ((x, y1), (1. - a) * b),
        ((x1, y1), a * b),
    ] {
        let px = image[point];
        let alpha = px[3] as f32 * weight;
        pixel[3] += alpha;
        for i in 0..3 {
            pixel[i] += px[i] as f32 * alpha;
        }
    }
    if pixel[3] > 0. {
        let alpha = pixel[3];
        for c in &mut pixel[..3] {
            *c /= alpha;
        }
    }
    Rgba(pixel.map(|v| v.round() as u8))
}

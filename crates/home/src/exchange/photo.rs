use super::ModelVertex;
use crate::*;
use image::RgbaImage;
mod capture;
mod depth;
mod hull;
use capture::Capture;
pub use capture::*;

fn paper(image: &RgbaImage, mask: &PhotoMask) -> [u8; 4] {
    let (w, h) = image.dimensions();
    let rgba = |x, y| image[(x, y)].0;
    if let Some([x, y]) = mask.background {
        rgba(
            (x as u32 * w / 10000).min(w - 1),
            (y as u32 * h / 10000).min(h - 1),
        )
    } else {
        let corners = [
            rgba(0, 0),
            rgba(w - 1, 0),
            rgba(0, h - 1),
            rgba(w - 1, h - 1),
        ];
        std::array::from_fn(|k| {
            let mut values = corners.map(|c| c[k]);
            values.sort_unstable();
            ((values[1] as u16 + values[2] as u16) / 2) as u8
        })
    }
}
fn foreground(px: [u8; 4], bg: [u8; 4], tolerance: u16) -> bool {
    px[3] > 80
        && (bg[3] < 80 || (0..3).map(|i| px[i].abs_diff(bg[i]) as u16).sum::<u16>() > tolerance)
}

/// Measure the source edges independently of the bounded preview mesh.
/// Edits made with a brush refer to the displayed mask's occupied cells.
pub fn photo_bounds(image: &RgbaImage, mask: &PhotoMask) -> Option<[f32; 4]> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 || !mask.valid() {
        return None;
    }
    if !mask.corrections.is_empty() {
        return strip_bounds(&photo_strips(image, mask));
    }
    if !mask.outline.is_empty() {
        return Some(
            mask.outline
                .iter()
                .fold([1., 0., 1., 0.], |[l, r, t, b], &[x, y]| {
                    let (x, y) = (x as f32 / 10000., y as f32 / 10000.);
                    [l.min(x), r.max(x), t.min(y), b.max(y)]
                }),
        );
    }
    let bg = paper(image, mask);
    let mut bounds = [w, 0, h, 0];
    for (x, y, px) in image.enumerate_pixels() {
        if foreground(px.0, bg, mask.tolerance) {
            let [l, r, t, b] = bounds;
            bounds = [l.min(x), r.max(x + 1), t.min(y), b.max(y + 1)];
        }
    }
    let [l, r, t, b] = bounds;
    (r > l && b > t).then(|| {
        [
            l as f32 / w as f32,
            r as f32 / w as f32,
            t as f32 / h as f32,
            b as f32 / h as f32,
        ]
    })
}
/// Recover multiple disjoint spans per column, so an open frame, a recess or
/// space under the arm of a chair stays open. Sample count bounds mesh size.
pub fn photo_strips(image: &RgbaImage, mask: &PhotoMask) -> Vec<[f32; 4]> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return vec![];
    }
    let bg = paper(image, mask);
    let boundary: Vec<_> = mask
        .outline
        .iter()
        .map(|v| pt(v[0] as f64, v[1] as f64) / 10_000.)
        .collect();
    let n = 96u32.min(w);
    let rows = 160u32.min(h);
    let mut bits = vec![false; (n * rows) as usize];
    for k in 0..n {
        let x = (k as f64 + 0.5) / n as f64;
        for row in 0..rows {
            let y = (row as f64 + 0.5) / rows as f64;
            bits[(k * rows + row) as usize] = if boundary.len() >= 3 {
                inside(pt(x, y), &boundary)
            } else {
                foreground(
                    image[((x * w as f64) as u32, (y * h as f64) as u32)].0,
                    bg,
                    mask.tolerance,
                )
            };
        }
    }
    correct(&mut bits, [n, rows], [w, h], &mask.corrections);
    let mut columns = vec![];
    for k in 0..n {
        let mut start = None;
        let mut spans = vec![];
        for row in 0..=rows {
            if row < rows && bits[(k * rows + row) as usize] {
                start.get_or_insert(row);
            } else if let Some(first) = start.take() {
                spans.push((first, row));
            }
        }
        // Keep the longest spans in high-frequency, noisy photographs.
        spans.sort_by_key(|&(a, b)| std::cmp::Reverse(b - a));
        for (first, last) in spans.into_iter().take(6) {
            columns.push([
                k as f32 / n as f32,
                (k + 1) as f32 / n as f32,
                first as f32 / rows as f32,
                last as f32 / rows as f32,
            ])
        }
    }
    columns
}
pub fn strip_bounds(strips: &[[f32; 4]]) -> Option<[f32; 4]> {
    if strips.is_empty() {
        return None;
    }
    Some(
        strips
            .iter()
            .fold([1., 0., 1., 0.], |[a, b, c, d], &[u, v, t, q]| {
                [a.min(u), b.max(v), c.min(t), d.max(q)]
            }),
    )
}
/// Return real-world width and height of the masked object, using two
/// landmarks on the same front plane and the measured distance between them.
pub fn photo_scale(
    dims: [u32; 2],
    bounds: [f32; 4],
    landmarks: [[u16; 2]; 2],
    mm: f64,
) -> Result<[f64; 2]> {
    let size = pt(dims[0] as f64, dims[1] as f64);
    let [a, b] = landmarks.map(|p| pt(p[0] as f64, p[1] as f64) * size / 10000.);
    if a.distance(b) < 1. {
        return Err("Choose two distinct reference points.".into());
    }
    let [left, right, top, bottom] = bounds;
    let scaled = pt((right - left) as f64, (bottom - top) as f64) * size * mm / a.distance(b);
    if !scaled.is_finite() || scaled.min_element() < 1. || scaled.max_element() > 100000. {
        return Err("Check the measured length and the outline.".into());
    }
    Ok(scaled.to_array())
}

fn correct(bits: &mut [bool], [n, m]: [u32; 2], [w, h]: [u32; 2], strokes: &[Retouch]) {
    let source = pt(w as f64, h as f64);
    for stroke in strokes {
        brush_pixels(
            [n, m],
            source,
            Point::ZERO,
            source,
            stroke.radius,
            &stroke.points,
            |u, v| bits[(u * m + v) as usize] = stroke.keep,
        );
    }
}

fn brush_pixels(
    [n, m]: [u32; 2],
    source: Point,
    origin: Point,
    extent: Point,
    radius: u16,
    points: &[[u16; 2]],
    mut mark: impl FnMut(u32, u32),
) {
    let size = pt(n as f64, m as f64);
    let scale = extent / size;
    let Some(&[x, y]) = points.first() else {
        return;
    };
    let radius = (radius as f64 / 10000. * source.min_element()).max(scale.length() * 0.5);
    let mut a = pt(x as f64, y as f64) * source / 10000. - origin;
    for &[x, y] in points {
        let b = pt(x as f64, y as f64) * source / 10000. - origin;
        let first = ((a.min(b) - Point::splat(radius)) / scale).max(Point::ZERO);
        let last = ((a.max(b) + Point::splat(radius)) / scale).ceil().min(size);
        let d = b - a;
        let denom = d.length_squared().max(1e-12);
        for u in first.x as u32..last.x as u32 {
            for v in first.y as u32..last.y as u32 {
                let p = pt(u as f64 + 0.5, v as f64 + 0.5) * scale;
                let t = ((p - a).dot(d) / denom).clamp(0., 1.);
                if p.distance_squared(a + d * t) <= radius * radius {
                    mark(u, v);
                }
            }
        }
        a = b;
    }
}

pub fn photo_ratio(p: &Project, i: &Item, view: PhotoView) -> Result<f64> {
    let img = photo_image(p, i, view)?;
    let automatic = PhotoMask::default();
    let mask = i.mask(view).unwrap_or(&automatic);
    if !mask.valid() {
        return Err("Check the outline and brush corrections.".into());
    }
    let [a, b, c, d] = photo_bounds(&img, mask)
        .ok_or("No silhouette found. Lower the tolerance or trace the outline.")?;
    Ok((b - a) as f64 * img.width() as f64 / ((d - c) as f64 * img.height() as f64))
}

/// Scale a second view using the dimension shared with the front plane.
pub fn depth_from_photo(p: &Project, i: &Item, view: PhotoView) -> Result<f64> {
    let ratio = photo_ratio(p, i, view)?;
    let mm = match view {
        PhotoView::Side => i.height * ratio,
        PhotoView::Top => i.width / ratio,
        PhotoView::Front => return Err("Measure depth or add a side or top photo.".into()),
    };
    if !(1.0..=100_000.).contains(&mm) {
        return Err("Check the measured length and the outline.".into());
    }
    Ok(mm)
}

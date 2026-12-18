use crate::*;
use image::RgbaImage;

/// Recover multiple disjoint spans per column, so an open frame, a recess or
/// space under the arm of a chair stays open. Sample count bounds mesh size.
pub fn photo_strips(image: &RgbaImage, mask: &PhotoMask) -> Vec<[f32; 4]> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return vec![];
    }
    let rgba = |x, y| image[(x, y)].0;
    let bg = if let Some([x, y]) = mask.background {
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
    };
    let boundary: Vec<_> = mask
        .outline
        .iter()
        .map(|v| pt(v[0] as f64, v[1] as f64) / 10_000.)
        .collect();
    let mut columns = vec![];
    let n = 96u32.min(w);
    let rows = 160u32.min(h);
    for k in 0..n {
        let mut start = None;
        let mut spans = vec![];
        let x = (k as f64 + 0.5) / n as f64;
        for row in 0..=rows {
            let y = (row as f64 + 0.5) / rows as f64;
            let occupied = if row == rows {
                false
            } else if boundary.len() >= 3 {
                inside(pt(x, y), &boundary)
            } else {
                let px = rgba((x * w as f64) as u32, (y * h as f64) as u32);
                px[3] > 80
                    && (bg[3] < 80
                        || (0..3).map(|i| px[i].abs_diff(bg[i]) as u16).sum::<u16>()
                            > mask.tolerance)
            };
            if occupied {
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

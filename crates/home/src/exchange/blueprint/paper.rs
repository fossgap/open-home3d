//! Normalise photographed paper before measuring stroke centres. Keep the
//! page dimensions, source file and calibration unchanged.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TraceInk {
    #[default]
    Auto,
    Dark,
    Light,
}

fn brightness([r, g, b, _]: [u8; 4]) -> u8 {
    ((54 * u16::from(r) + 183 * u16::from(g) + 19 * u16::from(b)) / 256) as u8
}

fn quantile(hist: &[u64; 256], per_mille: u64) -> i32 {
    let target = hist.iter().sum::<u64>() * per_mille;
    let mut sum = 0;
    for (i, &weight) in hist.iter().enumerate() {
        sum += weight;
        if 1000 * sum >= target {
            return i as i32;
        }
    }
    255
}

/// Estimate paper from the median, then look for the longer contrasting
/// tail. A shadowed grey page with even darker ink still has a dark tail.
/// A transparent sheet has no paper. In that case sample the strokes.
fn light_ink(image: &image::RgbaImage) -> bool {
    let mut hist = [0u64; 256];
    let mut total = 0;
    for p in image.pixels() {
        let weight = u64::from(p[3]);
        hist[usize::from(brightness(p.0))] += weight;
        total += weight;
    }
    if total == 0 {
        return false;
    }
    let mid = quantile(&hist, 500);
    if 2 * total < 255 * u64::from(image.width()) * u64::from(image.height()) {
        return mid > 127;
    }
    let (dark, bright) = (quantile(&hist, 3), quantile(&hist, 997));
    mid < 168 && (bright - mid > mid - dark + 16 || (bright - dark <= 16 && mid < 96))
}

/// Invert only the working image. Keep the alpha channel until after the
/// conversion so white CAD lines on transparent pixels survive flattening.
pub(super) fn dark_lines(image: &mut image::RgbaImage, ink: TraceInk) {
    if ink == TraceInk::Light || (ink == TraceInk::Auto && light_ink(image)) {
        for p in image.pixels_mut() {
            let v = 255 - brightness(p.0);
            p.0[..3].fill(v);
        }
    }
}

/// Display the same contrast in the plan and the perspective tool. Leave
/// opacity under the editor's control so the working grid can show through.
pub fn blueprint_image(bytes: &[u8], ink: TraceInk) -> Result<image::RgbaImage> {
    let mut image = crate::exchange::decode_image(bytes)?;
    dark_lines(&mut image, ink);
    Ok(image)
}

/// Measurements use a threshold, but the symbol classifier also samples
/// continuous greys. Map faded prints to the classifier's intensity range.
/// The same strictly increasing stretch across the ink cutoff preserves
/// every decision about which pixels belong to a wall.
fn contrast(page: &mut GrayImage, threshold: &mut u8) {
    let mut hist = [0u64; 256];
    for p in page.pixels() {
        hist[p[0] as usize] += 1;
    }
    let ink = quantile(&hist, 3);
    let background = quantile(&hist, 500);
    if background >= 180 && ink <= 122 {
        return;
    }
    if !(ink < i32::from(*threshold) && i32::from(*threshold) < background) {
        return;
    }
    let lut: [u8; 256] = std::array::from_fn(|value| {
        ((value as i32 - ink) * 255 / (background - ink)).clamp(0, 255) as u8
    });
    *threshold = lut[*threshold as usize];
    for p in page.pixels_mut() {
        p[0] = lut[p[0] as usize];
    }
}

pub(super) fn prepare(page: &mut GrayImage, options: &mut TraceOptions) {
    let (w, h) = page.dimensions();
    if options.shadows {
        // Use the brightest neighbourhood paper samples as a local white
        // point. A dark wall in a single tile must not turn white.
        let step = (w.max(h) / 32).clamp(12, 72);
        let stride = w.div_ceil(step);
        let rows = h.div_ceil(step);
        let mut white = vec![0u8; (stride * rows) as usize];
        for (x, y, p) in page.enumerate_pixels() {
            let at = ((y / step) * stride + x / step) as usize;
            white[at] = white[at].max(p[0]);
        }
        let source = white.clone();
        for y in 0..rows {
            for x in 0..stride {
                let peak = &mut white[(y * stride + x) as usize];
                for dy in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                    for dx in x.saturating_sub(1)..=(x + 1).min(stride - 1) {
                        *peak = (*peak).max(source[(dy * stride + dx) as usize]);
                    }
                }
            }
        }
        for (x, y, p) in page.enumerate_pixels_mut() {
            let bg = white[((y / step) * stride + x / step) as usize].max(40);
            p[0] = ((p[0] as u16 * 255 / u16::from(bg)).min(255)) as u8;
        }
    }
    if options.recognize {
        contrast(page, &mut options.threshold);
    }
    if !options.clean || w < 3 || h < 3 {
        return;
    }
    // A majority filter would erase single-pixel window rails and narrow
    // double outlines. Restrict changes to isolated ink and pinholes.
    let bits: Vec<_> = page
        .pixels()
        .map(|p| u8::from(p[0] < options.threshold))
        .collect();
    let stride = w as usize;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let here = (y * w + x) as usize;
            let neighbours = [here - stride, here, here + stride]
                .iter()
                .map(|&i| bits[i - 1] + bits[i] + bits[i + 1])
                .sum::<u8>()
                - bits[here];
            if neighbours == 0 || neighbours >= 7 {
                let on = neighbours != 0;
                if on != (bits[here] != 0) {
                    page[(x, y)][0] = if on { 0 } else { 255 };
                }
            }
        }
    }
}

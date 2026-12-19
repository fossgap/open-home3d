//! Normalise photographed paper before measuring stroke centres. Neither
//! operation changes the page dimensions, stored file or calibration.
use super::*;

pub(super) fn prepare(page: &mut GrayImage, options: TraceOptions) {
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

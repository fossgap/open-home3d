//! Material samples are capabilities scoped to one chat turn. The model
//! gets an ID, the visible label and the measured RGB, never encoded texels.
use home_model::{Result, SampleRef, SurfacePatch, furniture::Swatch};
use image::{RgbaImage, imageops};
use serde_json::{Value, json};

#[derive(Default)]
pub(super) struct Samples(Vec<Measured>);

#[derive(PartialEq)]
pub(super) struct Measured {
    pub swatch: Swatch,
    pub detail: Option<SurfacePatch>,
    pub proof: SampleRef,
    pub photo: bool,
}

impl Samples {
    pub fn get(&self, id: usize) -> Result<&Measured> {
        id.checked_sub(1)
            .and_then(|i| self.0.get(i))
            .ok_or_else(|| {
                "Use a sample_id from inspect_product_image or sample_material this turn.".into()
            })
    }

    pub fn add(&mut self, measured: Measured) -> Result<Value> {
        let index = if let Some(i) = self.0.iter().position(|v| v == &measured) {
            i
        } else {
            if self.0.len() >= 48 {
                return Err("Use existing samples in this turn.".into());
            }
            self.0.push(measured);
            self.0.len() - 1
        };
        let m = &self.0[index];
        Ok(
            json!({"sample_id":index+1, "average_rgb":m.proof.rgb, "label":m.proof.label,
            "kind":if m.photo {"photo"} else if m.proof.courses {"planks"} else {"swatch"}}),
        )
    }
}

impl Measured {
    pub fn local(swatch: Swatch) -> Result<Self> {
        Ok(Self {
            proof: SampleRef {
                rgb: swatch.average()?,
                source: None,
                label: None,
                page: None,
                courses: false,
            },
            swatch,
            detail: None,
            photo: false,
        })
    }
}

/// A flooring visual may show several *installed* courses. Locate a clean
/// board span in each course before using the editor's exact joint geometry.
/// Candidate joints must run most of the way down a course, unlike wood pores.
fn board_span(row: &RgbaImage, across: f64) -> (u32, u32) {
    let w = row.width();
    let span = (w as f64 / across).round() as u32;
    if span + 4 >= w || span < 16 {
        return (0, w);
    }
    let score = |x: u32| -> u32 {
        if x == 0 || x >= w {
            return 0;
        }
        (0..row.height())
            .map(|y| {
                let a = row.get_pixel(x - 1, y).0;
                let b = row.get_pixel(x, y).0;
                (0..3)
                    .map(|i| u32::from(a[i].abs_diff(b[i]).min(30)))
                    .sum::<u32>()
            })
            .sum()
    };
    let scores = (0..=w).map(score).collect::<Vec<_>>();
    let margin = (span / 12).max(2);
    // Find a pair of likely ends separated by approximately one board,
    // allowing the edge of a cropped product image to serve as one end.
    let mut best = (0, 0, span);
    for start in 0..=w - span + margin {
        let expected = start + span;
        for end in expected - margin..=w.min(expected + margin) {
            let rank = (scores[start as usize] + scores[end as usize]) * 2
                + scores[start as usize].min(scores[end as usize]);
            let rank = rank.saturating_sub(end.abs_diff(expected) * row.height() / margin);
            if rank > best.0 {
                best = (rank, start, end);
            }
        }
    }
    let pad = (span / 100).clamp(2, 8);
    (best.1 + pad, best.2 - best.1 - pad * 2)
}

pub(super) fn crop(
    image: &RgbaImage,
    [left, top, right, bottom]: [f64; 4],
    vertical: bool,
    rows: u32,
    across: f64,
) -> Result<(Swatch, Option<SurfacePatch>)> {
    let bad = "Choose a clean material region inside the image.";
    if ![left, top, right, bottom]
        .iter()
        .all(|n| (0.0..=1.0).contains(n))
        || !(1..=24).contains(&rows)
        || !(1.0..=12.0).contains(&across)
    {
        return Err(bad.into());
    }
    let [x, r] = [left, right].map(|u| (u * f64::from(image.width())).round() as u32);
    let [y, b] = [top, bottom].map(|v| (v * f64::from(image.height())).round() as u32);
    if r < x + 6 || b < y + 6 {
        return Err(bad.into());
    }
    let mut area = imageops::crop_imm(image, x, y, r - x, b - y).to_image();
    if vertical {
        area = imageops::rotate90(&area);
    }
    let target = SurfacePatch::mean(&area);
    let mut tile = if rows <= 1 {
        imageops::resize(&area, 256, 256, imageops::FilterType::Lanczos3)
    } else {
        if area.height() < 8 * rows {
            return Err(bad.into());
        }
        let mut tile = RgbaImage::new(512, 512);
        for i in 0..8 {
            let n = if rows > 8 { i * rows / 8 } else { i % rows };
            let edge = (area.height() / rows / 36).max(1);
            let start = n * area.height() / rows + edge;
            let end = (n + 1) * area.height() / rows - edge;
            let strip = imageops::crop_imm(&area, 0, start, area.width(), end - start).to_image();
            let (x, w) = board_span(&strip, across);
            let piece = imageops::crop_imm(&strip, x, 0, w, strip.height()).to_image();
            let band = imageops::resize(&piece, 512, 64, imageops::FilterType::Lanczos3);
            imageops::replace(&mut tile, &band, 0, i64::from(i * 64));
        }
        tile
    };
    SurfacePatch::match_mean(&mut tile, target);
    let mut reduced = imageops::resize(&tile, 128, 128, imageops::FilterType::Lanczos3);
    SurfacePatch::match_mean(&mut reduced, target);
    let swatch = Swatch::from_rgb_patch(&reduced)?;
    Ok((swatch, SurfacePatch::detailed(&tile)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn board_fields_preserve_course_colours_and_the_mean_of_the_original() {
        let image = RgbaImage::from_fn(960, 512, |x, y| {
            let red = (80 + y / 64 * 8) as u8;
            let v = if x % 480 == 0 {
                98
            } else if x % 6 < 3 {
                136
            } else {
                124
            };
            Rgba([red, v, 106, 255])
        });
        let whole = [0., 0., 1., 1.];
        let (patch, detail) = crop(&image, whole, false, 8, 2.).unwrap();
        assert!(detail.is_some());
        assert_eq!(patch.average().unwrap(), SurfacePatch::mean(&image));
        let unpack = patch.image().unwrap();
        for row in 0..8 {
            assert_eq!(unpack.get_pixel(4, row * 16 + 6)[0], (80 + row * 8) as u8);
        }
        let turned = imageops::rotate270(&image);
        assert_eq!(crop(&turned, whole, true, 8, 2.).unwrap().0, patch);
        for bad in [
            [0., 0., 0.4, -1.],
            [0.8, 0.1, 0.6, 0.5],
            [0., 0., 0.003, 0.8],
        ] {
            assert!(crop(&image, bad, false, 1, 1.).is_err());
        }
        assert!(crop(&image, whole, false, 0, 1.).is_err());
        assert!(crop(&image, whole, false, 25, 1.).is_err());
        assert!(crop(&image, whole, false, 10, 0.).is_err());
    }
}

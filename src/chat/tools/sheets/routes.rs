//! Locate nearby parallel sequences of dashes. A candidate is a reason to
//! inspect the sheet, never proof that two fittings are electrically linked.
use super::*;
use image::RgbaImage;

// Return the fraction covered by a sustained train of short strokes. Track
// local contrast, since an antialiased dot can be only slightly darker than
// the gap next to it. A continuous wall or a single tick cannot qualify.
fn coverage(samples: impl ExactSizeIterator<Item = u8>) -> f64 {
    let len = samples.len();
    let (mut descending, mut extreme) = (true, 255u8);
    let (mut count, mut first, mut last, mut span) = (0, 0, 0, 0);
    for (i, v) in samples.enumerate() {
        if (descending && v <= extreme) || (!descending && v >= extreme) {
            extreme = v;
        } else if extreme.abs_diff(v) >= 35 {
            extreme = v;
            descending = !descending;
            if !descending {
                continue;
            }
            if count == 0 || i - last > 12 {
                first = i;
                count = 0;
            }
            last = i;
            count += 1;
            if count >= 6 && i - first >= 15 {
                span = span.max(i - first + 1);
            }
        }
    }
    span as f64 / len.max(1) as f64
}

enum Reading {
    Aligned,
    Offset(usize, u32, f64),
    Unclear,
}

fn sample(pixels: &RgbaImage, a: Point, b: Point) -> Reading {
    let extent = (b - a).abs();
    let along = usize::from(extent.y > extent.x);
    let cross = 1 - along;
    let size = [pixels.width(), pixels.height()];
    let at = (a[cross] + b[cross]) * 0.5;
    if extent[along] < 35.
        || extent[cross] > 2.5
        || a[along].min(b[along]) < 0.
        || a[along].max(b[along]) >= size[along] as f64
        || !(0. ..size[cross] as f64).contains(&at)
    {
        return Reading::Unclear;
    }
    let lo = a[along].min(b[along]).round() as u32 + 2;
    let hi = a[along].max(b[along]).round() as u32 - 1;
    let row = at.round() as u32;
    let mut scores = vec![];
    for line in row.saturating_sub(14)..=(row + 14).min(size[cross] - 1) {
        let score = coverage((lo..hi).map(|pos| {
            let (x, y) = if along == 0 { (pos, line) } else { (line, pos) };
            let [r, g, b, _] = pixels.get_pixel(x, y).0;
            let dark = r.min(g).min(b);
            if r.max(g).max(b) - dark <= 25 {
                dark
            } else {
                255
            }
        }));
        if score > 0. {
            scores.push((line, score));
        }
    }
    let Some(&(best, peak)) = scores.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Reading::Unclear;
    };
    // Two well supported runs could be different circuits. Don't pick one.
    if peak < 0.40
        || scores
            .iter()
            .any(|&(line, score)| line.abs_diff(best) > 2 && score >= 0.84 * peak)
    {
        return Reading::Unclear;
    }
    if (best as f64 - at).abs() <= 3. {
        return Reading::Aligned;
    }
    if scores
        .iter()
        .any(|&(line, score)| (line as f64 - at).abs() <= 3. && score >= 0.7 * peak)
    {
        return Reading::Unclear;
    }
    Reading::Offset(cross, best, peak)
}

pub(super) fn differences(pixels: &RgbaImage, level: &Level, frame: Frame) -> Vec<Value> {
    let mut aligned = 0;
    let mut findings = Vec::new();
    let mut budget = 256;
    for n in level
        .notes
        .iter()
        .filter(|n| {
            n.connection
                .as_ref()
                .is_some_and(|c| c.system != Service::Reference)
        })
        .take(96)
    {
        let path: Vec<_> = n.path(level).into_iter().map(|p| frame.pixel(p)).collect();
        for (index, segment) in path.windows(2).enumerate().take(budget) {
            budget -= 1;
            match sample(pixels, segment[0], segment[1]) {
                Reading::Aligned => aligned += 1,
                Reading::Offset(cross, px, score) => {
                    let axis = if cross == 0 { "x" } else { "y" };
                    findings.push((score, json!([n.id, index, axis, px])));
                }
                Reading::Unclear => (),
            }
        }
        if budget == 0 {
            break;
        }
    }
    // Require corroboration elsewhere on the same sheet for incomplete
    // strokes, e.g. where a height label obscures half the printed line.
    findings
        .into_iter()
        .filter(|(score, _)| *score >= 0.80 || aligned >= 3)
        .map(|(_, hint)| hint)
        .take(8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn sheet() -> RgbaImage {
        RgbaImage::from_pixel(220, 190, Rgba([255; 4]))
    }

    fn horizontal(im: &mut RgbaImage, y: u32, ink: u8) {
        for x in 20..200 {
            if x % 8 < 4 {
                im.put_pixel(x, y, Rgba([ink, ink, ink, 255]));
            }
        }
    }

    #[test]
    fn compares_a_calibrated_dashed_path_but_not_solid_strokes_or_ambiguous_neighbors() {
        let mut pixels = sheet();
        let mut p = Project::blank();
        let frame = Frame {
            image: 1,
            origin: pt(10., 10.),
            mm_per_pixel: 20.,
            y_mm_per_pixel: Some(10.),
            ..Default::default()
        };
        let id = Command::Connect {
            name: "Hall".into(),
            system: Service::Lighting,
            color: None,
            from: None,
            to: None,
            points: vec![pt(200., 500.), pt(3800., 500.), pt(3800., 1400.)],
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        let l = &mut p.levels[0];
        for x in 15..205 {
            pixels.put_pixel(x, 57, Rgba([20, 20, 20, 255]));
        }
        assert!(differences(&pixels, l, frame).is_empty());
        horizontal(&mut pixels, 50, 150);
        for y in 60..150 {
            if y % 5 < 3 {
                pixels.put_pixel(193, y, Rgba([180, 180, 180, 255]));
            }
        }
        let hints = differences(&pixels, l, frame);
        assert_eq!(
            hints,
            vec![json!([id, 0, "y", 50]), json!([id, 1, "x", 193])]
        );
        horizontal(&mut pixels, 69, 150);
        assert_eq!(
            differences(&pixels, l, frame),
            vec![json!([id, 1, "x", 193])]
        );
        l.notes[0].connection.as_mut().unwrap().system = Service::Reference;
        assert!(differences(&pixels, l, frame).is_empty());
    }

    #[test]
    fn aligned_and_clipped_or_diagonal_segments_do_not_suggest_changes() {
        let mut image = sheet();
        horizontal(&mut image, 80, 40);
        let b = pt(200., 81.);
        assert!(matches!(sample(&image, b, pt(20., 81.)), Reading::Aligned));
        for start in [
            pt(200., 80.),
            pt(180., 81.),
            pt(-100., 80.),
            pt(0., 6.),
            pt(230., 81.),
        ] {
            assert!(matches!(sample(&image, start, b), Reading::Unclear));
        }
    }
}

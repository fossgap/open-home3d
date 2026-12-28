//! Source checks complement geometry validation. Only report discrepancies
//! with a strong alternative on this sheet. Missing ink is not a defect.
use super::*;

pub(in crate::chat::tools) fn verify(
    source: &Attachment,
    frame: Frame,
    level: &Level,
) -> Result<Value> {
    frame.map(frame.origin)?;
    let pixels = source.pixels()?;
    let (swings, pivots) = swings::differences(&pixels, level, frame);
    let mut result = json!({});
    if !swings.is_empty() {
        result["door_id_drawnPercent_possibleSheetPercent"] = json!(swings);
    }
    if !pivots.is_empty() {
        result["door_ids_possible_opposite_hinge"] = json!(pivots);
    }
    let bends = routes::differences(&pixels, level, frame);
    if !bends.is_empty() {
        result["route_id_segmentIndex_axis_possibleSheetPixel"] = json!(bends);
    }
    let points = level
        .items
        .iter()
        .filter(|i| i.kind == "dcl")
        .take(96)
        .collect::<Vec<_>>();
    if points.len() >= 4 {
        let region = [0, 0, pixels.width(), pixels.height()];
        let marks = components(classify(&pixels, region), region, 12);
        let shifts = lighting(&points, frame, &marks);
        if !shifts.is_empty() {
            result["light_id_possibleSheetX_Y_distanceMm"] = json!(shifts);
        }
    }
    if result.as_object().is_some_and(|o| !o.is_empty()) {
        result["check"] = json!(
            "Possible differences in the source ink. Check the indicated symbols in a detail before editing. The door value is percent of a quarter turn. Route segment indices start at zero. Verify dashes before using draw_connections reroute."
        );
    }
    Ok(result)
}

fn centre(mark: &Mark) -> Point {
    pt(mark.1[0] as f64, mark.1[1] as f64)
}

fn similar(a: &Mark, b: &Mark) -> bool {
    a.2 == b.2
        && a.1[2].abs_diff(b.1[2]) <= 2
        && a.1[3].abs_diff(b.1[3]) <= 2
        && a.0.abs_diff(b.0) * 4 <= a.0.max(b.0)
}

// Learn the printed symbol from several correctly positioned ceiling points.
// Ignore crowded or ambiguous alternatives. Never assign meaning by hue alone.
fn lighting(points: &[&Item], frame: Frame, marks: &[Mark]) -> Vec<[u64; 4]> {
    let compact = marks
        .iter()
        .filter(|(_, [_, _, w, h], _)| {
            (4..=36).contains(w) && (4..=36).contains(h) && w.abs_diff(*h) * 2 <= *w.max(h)
        })
        .take(4097)
        .collect::<Vec<_>>();
    if compact.len() > 4096 {
        return vec![];
    }
    let colocated = |item: &Item, mark: &Mark| {
        centre(mark).distance(frame.pixel(item.pos)) <= 2. + mark.1[2].max(mark.1[3]) as f64 * 0.5
    };
    let samples = points
        .iter()
        .filter_map(|item| {
            compact
                .iter()
                .copied()
                .filter(|m| colocated(item, m))
                .min_by(|a, b| {
                    let pos = frame.pixel(item.pos);
                    pos.distance_squared(centre(a))
                        .total_cmp(&pos.distance_squared(centre(b)))
                })
        })
        .collect::<Vec<_>>();
    let Some(symbol) = samples.iter().find(|candidate| {
        samples.iter().filter(|m| similar(candidate, m)).count() * 3 >= points.len() * 2
    }) else {
        return vec![];
    };
    let matching = compact
        .into_iter()
        .filter(|m| similar(m, symbol))
        .collect::<Vec<_>>();
    let mut shifts = vec![];
    for item in points {
        if matching.iter().any(|m| colocated(item, m)) {
            continue;
        }
        let mut options = matching.iter().filter_map(|m| {
            let pos = centre(m);
            let d = item.pos.distance(frame.map(pos).ok()?);
            ((100.0..=600.0).contains(&d) && !points.iter().any(|other| colocated(other, m)))
                .then_some([item.id, pos.x as u64, pos.y as u64, d.round() as u64])
        });
        if let Some(first) = options.next()
            && options.next().is_none()
        {
            shifts.push(first);
            if shifts.len() == 8 {
                break;
            }
        }
    }
    shifts
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn sheet() -> RgbaImage {
        RgbaImage::from_pixel(360, 240, Rgba([255; 4]))
    }

    fn register() -> Frame {
        Frame {
            image: 1,
            origin: pt(12., 9.),
            mm_per_pixel: 10.,
            y_mm_per_pixel: Some(8.),
            ..Default::default()
        }
    }

    fn check(image: &RgbaImage, p: &Project) -> Value {
        let source = Attachment::prepare(image.clone().into()).unwrap();
        verify(&source, register(), &p.levels[0]).unwrap()
    }

    #[test]
    fn both_leaves_must_disagree_with_the_drawing_before_flagging_a_double_door() {
        let mut p = Project::blank();
        let wall = p.add_wall(0, pt(0., 320.), pt(3200., 320.));
        let id = Command::Open {
            wall,
            kind: OpeningKind::Door,
            width: 1600.,
            offset: 1600.,
            height: None,
            sill: None,
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        let fit = |p: &mut Project, plan_open| {
            Command::Fit {
                id,
                settings: Joinery {
                    style: DoorStyle::Double,
                    open: 100,
                    plan_open: Some(plan_open),
                    ..Default::default()
                },
                flip: false,
            }
            .apply(p, 0)
            .unwrap();
        };
        fit(&mut p, 50);
        let mut image = sheet();
        let key = "door_id_drawnPercent_possibleSheetPercent";
        assert_eq!(check(&image, &p), json!({}));
        // Projected pivot pixels are 96 and 248. Simulate a slight
        // registration error in each jamb and an unrelated dimension line.
        let stroke = |image: &mut RgbaImage, x, end| {
            for y in 49..end {
                image.put_pixel(x, y, Rgba([80, 80, 80, 255]));
            }
        };
        stroke(&mut image, 99, 144);
        stroke(&mut image, 249, 210);
        assert!(check(&image, &p).get(key).is_none());
        stroke(&mut image, 244, 144);
        assert_eq!(check(&image, &p)[key], json!([[id, 50, 100]]));
        fit(&mut p, 100);
        assert!(check(&image, &p).get(key).is_none());
    }

    #[test]
    fn ink_at_the_other_jamb_needs_a_matching_arc_to_flag_a_hinge() {
        let mut p = Project::blank();
        let wall = p.add_wall(0, pt(0., 320.), pt(3200., 320.));
        let id = Command::Open {
            wall,
            kind: OpeningKind::Door,
            width: 1000.,
            offset: 1600.,
            height: None,
            sill: None,
        }
        .apply(&mut p, 0)
        .unwrap()
        .unwrap();
        let fit = |p: &mut Project, right| {
            Command::Fit {
                id,
                settings: Joinery {
                    open: 100,
                    right,
                    ..Default::default()
                },
                flip: false,
            }
            .apply(p, 0)
            .unwrap();
        };
        fit(&mut p, false);
        let mut image = sheet();
        let key = "door_ids_possible_opposite_hinge";
        let ink = Rgba([90, 90, 90, 255]);
        // Right-hand jamb, sheet pixels. The two scales make a quarter ellipse.
        for y in 49..164 {
            image.put_pixel(218, y, ink);
        }
        assert!(check(&image, &p).get(key).is_none());
        for i in 0..=360 {
            let a = f64::from(i) * std::f64::consts::FRAC_PI_2 / 360.;
            image.put_pixel(
                (218. - 92. * a.cos()).round() as u32,
                (49. + 115. * a.sin()).round() as u32,
                ink,
            );
        }
        assert_eq!(check(&image, &p)[key], json!([id]));
        fit(&mut p, true);
        assert!(check(&image, &p).get(key).is_none());
    }

    #[test]
    fn lighting_review_learns_a_repeated_mark_and_skips_ambiguous_alternatives() {
        let mut p = Project::blank();
        let mut image = sheet();
        let mark = |image: &mut RgbaImage, x, y, color| {
            for u in x - 4..=x + 4 {
                for v in y - 4..=y + 4 {
                    image.put_pixel(u, v, Rgba(color));
                }
            }
        };
        let green = [30, 186, 45, 255];
        for x in [30u32, 105, 180, 255] {
            p.add_item(0, "dcl", register().map(pt(f64::from(x), 90.)).unwrap())
                .unwrap();
            if x != 255 {
                mark(&mut image, x, 90u32, green);
            }
        }
        let id = p.levels[0].items[3].id;
        let key = "light_id_possibleSheetX_Y_distanceMm";
        mark(&mut image, 255, 90, [210, 0, 20, 255]);
        assert!(check(&image, &p).get(key).is_none());
        mark(&mut image, 255, 125, green);
        assert_eq!(check(&image, &p)[key], json!([[id, 255, 125, 280]]));
        mark(&mut image, 285, 90, green);
        assert!(check(&image, &p).get(key).is_none());
        mark(&mut image, 255, 90, green);
        assert!(check(&image, &p).get(key).is_none());
    }
}

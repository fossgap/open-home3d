//! Compare the direction of a drawn door leaf with the ink on a registered
//! sheet. This is a review hint, never permission to move a door automatically.
use super::*;
use image::RgbaImage;

pub(super) fn differences(
    source: &RgbaImage,
    level: &Level,
    frame: Frame,
) -> (Vec<[u64; 3]>, Vec<Id>) {
    let mut differences = Vec::new();
    let mut pivots = Vec::new();
    let doors = level
        .walls
        .iter()
        .flat_map(|w| w.openings.iter().map(move |o| (w, o)))
        .filter(|(_, o)| {
            o.kind == OpeningKind::Door
                && o.original().is_none()
                && matches!(o.joinery.style, DoorStyle::Hinged | DoorStyle::Double)
        });
    for (wall, door) in doors.take(48) {
        let drawn = door.joinery.plan_open.unwrap_or(door.joinery.open);
        let leaves = door.plan_leaves(wall);
        if door.joinery.style == DoorStyle::Hinged && drawn >= 20 && pivots.len() < 12 {
            let leaf = leaves[0];
            // Compare the same symbol mirrored onto the opposite jamb.
            // Neither line nor arc alone is sufficient.
            if pivot_score(source, frame, leaf, drawn, false) <= 17
                && pivot_score(source, frame, leaf, drawn, true) >= 23
            {
                pivots.push(door.id);
                continue;
            }
        }
        // Both leaves of a double door must agree. A solitary adjacent
        // partition or a dimension line is not enough to suggest a change.
        let score = |percent: u8| {
            leaves
                .iter()
                .map(|leaf| {
                    let [a, b] = leaf.at(f64::from(percent) / 100.);
                    line_score(source, frame.pixel(a), frame.pixel(b))
                })
                .min()
                .unwrap_or(0)
        };
        // Closed positions often coincide with the wall line. No reliable
        // angle can be inferred from that evidence.
        if drawn > 0 && score(drawn) >= 14 {
            continue;
        }
        let mut best = (0, 0);
        for percent in (20..=100).step_by(2) {
            let hits = score(percent);
            if hits > best.0 || hits == best.0 && percent == 100 {
                best = (hits, percent);
            }
        }
        if best.0 >= 20 && best.1.abs_diff(drawn) >= 12 {
            differences.push([door.id, drawn.into(), best.1.into()]);
            if differences.len() >= 12 {
                break;
            }
        }
    }
    (differences, pivots)
}

// Score ink along the middle of the projected line, allowing a small parallel
// displacement for jambs, the choice of wall face and scan registration.
// Reject colour overlays, very short lines, blank and solid filled regions.
fn line_score(image: &RgbaImage, a: Point, b: Point) -> u8 {
    let d = b - a;
    let length = d.length();
    if length < 20. || length > f64::from(image.width().max(image.height())) * 2. {
        return 0;
    }
    let normal = d.perp() / length;
    let margin = (0.13 * length).round().clamp(2., 12.) as i32;
    let ink = |p| stroke(image, p);
    let mut best = 0;
    for offset in -margin..=margin {
        let origin = a + normal * f64::from(offset);
        let mut hits = 0;
        for i in 0..24 {
            let p = origin + d * (0.17 + 0.74 * f64::from(i) / 23.);
            if ink(p) && !(ink(p + normal * 3.) && ink(p - normal * 3.)) {
                hits += 1;
            }
        }
        // Long dimension lines and partitions often happen to run past
        // a jamb. The physical panel has to end near the expected tip.
        let keeps_going = || {
            (0..6)
                .filter(|i| {
                    let at = origin + d * (1.12 + 0.045 * f64::from(*i));
                    (-2..=2).any(|j| ink(at + normal * f64::from(j)))
                })
                .count()
                >= 4
        };
        if hits > best && !keeps_going() {
            best = hits;
        }
    }
    best
}

fn stroke(image: &RgbaImage, p: Point) -> bool {
    if p.x < 0. || p.y < 0. {
        return false;
    }
    image
        .get_pixel_checked(p.x.round() as u32, p.y.round() as u32)
        .is_some_and(|pixel| {
            let [r, g, b, a] = pixel.0;
            let hi = r.max(g).max(b);
            a >= 128 && hi <= 206 && hi - r.min(g).min(b) < 60
        })
}

// In addition to the leaf itself, look for the sweep arc terminating at
// its free end. Compare both in the same local registration. Drawing
// conventions can use the full rough opening or the clear leaf length.
fn pivot_score(source: &RgbaImage, frame: Frame, leaf: Leaf, percent: u8, opposite: bool) -> u8 {
    let [start, end] = leaf.at(0.);
    let axis = (end - start).normalize_or_zero();
    let origin = frame.pixel(if opposite { end } else { start });
    let project = |point: Point| {
        let v = point - start;
        let mirrored = end + v - 2. * axis.dot(v) * axis;
        frame.pixel(if opposite { mirrored } else { point }) - origin
    };
    let d = project(leaf.panel()[1]);
    let length = d.length();
    if length < 24. || length > f64::from(source.width().max(source.height())) * 2. {
        return 0;
    }
    let margin = (0.35 * length).min(20.) as i32;
    let width = (length * 0.018).clamp(0.7, 1.5);
    let normal = d.normalize_or_zero().perp() * width;
    let arc = (0..12)
        .map(|k| {
            let fraction = f64::from(percent) * (0.09 + 0.075 * f64::from(k)) / 100.;
            let ray = project(leaf.at(fraction)[1]);
            (ray, ray.normalize_or_zero() * width)
        })
        .collect::<Vec<_>>();
    let supported = |q, v| stroke(source, q) || stroke(source, q + v) || stroke(source, q - v);
    let mut best = 0;
    for dx in -margin..=margin {
        for dy in -margin..=margin {
            let p = origin + pt(f64::from(dx), f64::from(dy));
            let line = (0..12)
                .filter(|k| supported(p + d * (0.14 + 0.07 * f64::from(*k)), normal))
                .count();
            if line < 7 {
                continue;
            }
            for size in (92..=120).step_by(4) {
                let hits = arc
                    .iter()
                    .filter(|(v, n)| supported(p + *v * (f64::from(size) / 100.), *n))
                    .count();
                if hits >= 6 {
                    best = best.max(line + hits);
                    if best == 24 {
                        return 24;
                    }
                }
            }
        }
    }
    best as u8
}

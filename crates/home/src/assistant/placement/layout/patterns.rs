use super::*;

/// Return a copy in pattern space. Keep the original object's dimensions,
/// finish, height, price, identity and other customisations.
fn at(src: &Item, x: f64, y: f64, angle: f64) -> Item {
    let mut i = src.clone();
    i.pos = pt(x, y);
    i.angle = angle;
    i
}

pub(super) fn role(key: &str) -> &str {
    match key {
        "single" | "king-bed" | "platform-bed" | "canopy" | "bunk" => "bed",
        "loveseat" | "sofa-bed" => "sofa",
        "standing" | "corner-desk" => "desk",
        "round" | "tulip" | "oval" | "trestle" | "bistro" => "table",
        "windsor" | "cantilever" => "dining",
        "twin-basin" | "pedestal-basin" | "wall-basin" => "basin",
        "wall-toilet" => "toilet",
        "double-fridge" => "fridge",
        "drawers-unit" => "counter",
        _ => key,
    }
}

fn line(items: &[&Item], gap: f64) -> Vec<Item> {
    let mut start = 0.;
    let mut row = Vec::new();
    for item in items {
        row.push(at(item, start + item.width * 0.5, item.depth * 0.5, 0.));
        start += item.width + gap;
    }
    row
}

fn dining(table: &Item, seats: &[&Item], style: usize) -> Vec<Item> {
    let mut group = vec![at(table, 0., 0., 0.)];
    let count = seats.len();
    let w = table.width * 0.5;
    let d = table.depth * 0.5;
    if matches!(table.kind.as_str(), "round" | "tulip" | "bistro" | "oval") {
        for (k, i) in seats.iter().enumerate() {
            let angle = (k as f64 + if style % 2 == 1 { 0.5 } else { 0. }) * std::f64::consts::TAU
                / count as f64;
            // Put each chair on a tangent and let it face the table.
            let normal = Point::from_angle(angle);
            let half = pt(w, d);
            let p = (normal * half).normalize() * half + normal * (i.depth * 0.5 + 55.);
            group.push(at(i, p.x, p.y, angle.to_degrees() + 90.));
        }
    } else {
        let ends = match style % 3 {
            0 if count <= 4 => 0,
            1 if count > 2 => 2,
            _ if count > 1 => 1,
            _ => 0,
        };
        let sides = count - ends;
        for (k, i) in seats.iter().enumerate() {
            if k >= sides {
                let sign = if k == sides { 1. } else { -1. };
                group.push(at(i, sign * (w + i.depth * 0.5 + 55.), 0., sign * 90.));
                continue;
            }
            let n = if k % 2 == 0 {
                sides.div_ceil(2)
            } else {
                sides / 2
            };
            let x = (k / 2) as f64 + 0.5;
            let x = table.width * (x / n as f64 - 0.5);
            let z = d + i.depth * 0.5 + 55.;
            group.push(if k % 2 == 0 {
                at(i, x, -z, 0.)
            } else {
                at(i, x, z, 180.)
            });
        }
    }
    group
}

fn row_variants(parts: &[&Item], kind: &str) -> Vec<Vec<Item>> {
    let mut row = parts.to_vec();
    let mut out = Vec::new();
    if kind == "sink" {
        // Keep a work surface between the sink and cooker. The fridge
        // belongs at one end so it never cuts a worktop in two.
        row.sort_by_key(|i| match role(&i.kind) {
            "fridge" => 0,
            "sink" => 1,
            "counter" => 2,
            _ => 3,
        });
        out.push(line(&row, 0.));
        row.reverse();
        out.push(line(&row, 0.));
    } else {
        out.push(line(&row, 160.));
        row.reverse();
        out.push(line(&row, 160.));
    }
    out
}

/// Try complete patterns before dropping optional additions. The caller
/// keeps existing furniture even if only a smaller pattern will fit.
pub(super) fn related(anchor: &Item, pool: &[Item], variant: usize) -> Vec<Vec<Item>> {
    let mut out = Vec::new();
    let others = |kind: &str| {
        pool.iter()
            .filter(|i| i.id != anchor.id && role(&i.kind) == kind)
            .collect::<Vec<_>>()
    };
    let head = at(anchor, 0., 0., 0.);
    let w = anchor.width * 0.5;
    let d = anchor.depth * 0.5;
    match role(&anchor.kind) {
        "table" => {
            let seats = others("dining");
            for count in (1..=seats.len().min(12)).rev() {
                for step in 0..3 {
                    out.push(dining(anchor, &seats[..count], variant + step));
                }
            }
        }
        "desk" | "sofa" => {
            let office = role(&anchor.kind) == "desk";
            let partner = if office { "office" } else { "coffee" };
            if let Some(i) = others(partner).first() {
                for gap in if office { [60., 175.] } else { [440., 360.] } {
                    let z = d + i.depth * 0.5 + gap;
                    out.push(vec![
                        head.clone(),
                        at(i, 0., z, if office { 180. } else { 0. }),
                    ]);
                }
            }
        }
        "bed" => {
            let stands = others("nightstand");
            let mut sides = [-1., 1.];
            if variant % 2 == 1 {
                sides.reverse();
            }
            for side in sides {
                let stand = |s: &Item, sign: f64| {
                    at(s, sign * (w + 40. + s.width * 0.5), -d + s.depth * 0.5, 0.)
                };
                if let Some(storage) = others("wardrobe").first() {
                    let x = side * (w + 585. + storage.depth * 0.5);
                    let closet = at(storage, x, -d + storage.width * 0.5, 90. * side);
                    if let Some(s) = stands.first() {
                        out.push(vec![head.clone(), closet.clone(), stand(s, -side)]);
                    }
                    out.push(vec![head.clone(), closet]);
                }
                if let [a, b, ..] = stands.as_slice() {
                    out.push(vec![head.clone(), stand(a, -1.), stand(b, 1.)]);
                }
                if let Some(s) = stands.first() {
                    out.push(vec![head.clone(), stand(s, side)]);
                }
            }
            out.sort_by_key(|p| std::cmp::Reverse(p.len()));
        }
        kind @ ("sink" | "bath" | "basin") => {
            let mut parts = vec![anchor];
            let keys: &[&str] = match kind {
                "sink" => &["stove", "counter", "fridge"],
                "bath" => &["basin", "toilet"],
                _ => &["toilet"],
            };
            for key in keys {
                parts.extend(others(key));
            }
            parts.truncate(20);
            while parts.len() >= 2 {
                out.extend(row_variants(&parts, kind));
                parts.pop();
            }
        }
        _ => (),
    }
    out
}

pub(super) fn at_support(base: &Item, child: &Item, variant: usize) -> Vec<Pose> {
    let w = base.width * 0.5;
    let d = base.depth * 0.5;
    let (a, b) = (child.width * 0.5, child.depth * 0.5);
    let mut offsets = vec![];
    match (role(&base.kind), role(&child.kind)) {
        ("bed", "nightstand") => {
            for side in [-1., 1.] {
                offsets.push((pt(side * (w + a + 40.), -d + b), 0.));
            }
        }
        ("desk", "office") => offsets.push((pt(0., d + b + 60.), 180.)),
        ("sofa", "coffee") => {
            for gap in [440., 360.] {
                offsets.push((pt(0., d + b + gap), 0.));
            }
        }
        ("table", "dining") => {
            if matches!(base.kind.as_str(), "round" | "tulip" | "bistro" | "oval") {
                for turn in 0..8 {
                    let angle = (turn % 4) as f64 * 90. + if turn >= 4 { 45. } else { 0. };
                    let unit = Point::from_angle(angle.to_radians());
                    let half = pt(w, d);
                    let pos = (unit * half).normalize() * half + unit * (b + 55.);
                    offsets.push((pos, 90. + angle));
                }
            } else {
                for x in [-w * 0.5, w * 0.5, 0.] {
                    offsets.push((pt(x, -d - b - 55.), 0.));
                    offsets.push((pt(x, d + b + 55.), 180.));
                }
                offsets.extend([(pt(-w - b - 55., 0.), 270.), (pt(w + b + 55., 0.), 90.)]);
            }
        }
        _ => return vec![],
    }
    let rotate_by = variant % offsets.len();
    offsets.rotate_left(rotate_by);
    offsets
        .into_iter()
        .map(|(pos, turn)| Pose {
            origin: base.pos + rotate(pos, base.angle.to_radians()),
            angle: base.angle + turn,
        })
        .collect()
}

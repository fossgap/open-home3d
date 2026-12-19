use super::*;
// Retain the original six columns at the front for furniture consumers.
// Text fields may be supplied by an imported catalogue or an external file.
fn quote(s: &str) -> String {
    let neutral =
        if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\n', '\r']) {
            "'"
        } else {
            ""
        };
    format!("\"{neutral}{}\"", s.replace('"', "\"\""))
}
const HEADERS: [&str; 30] = [
    "Level",
    "Item",
    "Width mm",
    "Depth mm",
    "Height mm",
    "EUR",
    "Row",
    "Room",
    "ID",
    "Face",
    "Use",
    "Finish",
    "Colour",
    "Net m2",
    "Waste %",
    "Pieces",
    "Litres",
    "Quantity",
    "Unit",
    "Price per unit EUR",
    "Labour per m2 EUR",
    "Labour EUR",
    "Material EUR",
    "Pieces per pack",
    "Coats",
    "Coverage m2 per litre",
    "Litres per tin",
    "Counting",
    "Net m",
    "Labour per m EUR",
];
pub fn shopping(p: &Project) -> String {
    let estimate = p.estimate();
    let mut list = HEADERS.join(",");
    list.push('\n');
    let mut append = |kind: &str, cells: &[(usize, String)]| {
        let mut row = [""; HEADERS.len()];
        row[6] = kind;
        for (i, s) in cells {
            row[*i] = s;
        }
        list.push_str(&row.join(","));
        list.push('\n');
    };
    for l in &p.levels {
        for w in &l.walls {
            for o in w.openings.iter().filter(|o| o.joinery.price > 0.) {
                append(
                    "Opening",
                    &[
                        (0, quote(&l.name)),
                        (1, quote(&o.label())),
                        (2, o.width.to_string()),
                        (3, w.thickness.to_string()),
                        (4, o.height.to_string()),
                        (5, format!("{:.2}", cents(o.joinery.price))),
                        (8, o.id.to_string()),
                        (17, "1".into()),
                        (18, "Item".into()),
                    ],
                );
            }
        }
        for i in &l.items {
            let room = l
                .rooms
                .iter()
                .find(|r| r.contains(i.pos))
                .map_or("", |r| &r.name);
            append(
                "Furniture",
                &[
                    (0, quote(&l.name)),
                    (1, quote(&i.name)),
                    (2, i.width.to_string()),
                    (3, i.depth.to_string()),
                    (4, i.height.to_string()),
                    (5, format!("{:.2}", cents(i.price))),
                    (7, quote(room)),
                    (8, i.id.to_string()),
                    (17, "1".into()),
                    (18, "Item".into()),
                ],
            );
        }
    }
    for m in estimate.materials.values() {
        let r = &m.rate;
        let [red, green, blue] = m.surface.color;
        let common = [
            (1, quote(&m.name)),
            (10, m.work.label().into()),
            (11, m.surface.finish.label().into()),
            (12, format!("#{red:02X}{green:02X}{blue:02X}")),
        ];
        for u in &m.uses {
            let mut cells = common.to_vec();
            cells.extend([
                (0, quote(&p.levels[u.level].name)),
                (7, quote(&u.location(p))),
                (
                    8,
                    u.wall
                        .map(|(id, _)| id)
                        .or(u.room)
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                ),
                (
                    9,
                    u.wall
                        .map(|(_, side)| format!("{side:?}"))
                        .unwrap_or_default(),
                ),
                (13, format!("{:.6}", u.area)),
                (15, u.pieces.map(|v| v.to_string()).unwrap_or_default()),
            ]);
            if let Some([depth, height]) = m.profile {
                cells.extend([
                    (3, depth.to_string()),
                    (4, height.to_string()),
                    (28, format!("{:.6}", u.length)),
                ]);
            }
            append("Measurement", &cells);
        }
        let mut cells = common.to_vec();
        cells.extend([
            (5, format!("{:.2}", m.total())),
            (13, format!("{:.6}", m.area)),
            (14, r.waste.to_string()),
            (17, format!("{:.6}", m.quantity)),
            (18, r.unit.label().into()),
            (19, r.price.to_string()),
            (
                if m.profile.is_some() { 29 } else { 20 },
                r.labour.to_string(),
            ),
            (21, format!("{:.2}", m.labour)),
            (22, format!("{:.2}", m.cost)),
        ]);
        if let Some([depth, height]) = m.profile {
            cells.extend([
                (3, depth.to_string()),
                (4, height.to_string()),
                (28, format!("{:.6}", m.length)),
            ]);
        }
        if let Some(pieces) = m.pieces {
            let counting = if m.approximate {
                "Area fallback"
            } else if r.count_cuts {
                "Grid"
            } else {
                "Area"
            };
            cells.extend([
                (2, r.tile[0].to_string()),
                (4, r.tile[1].to_string()),
                (15, pieces.to_string()),
                (27, counting.into()),
            ]);
            if r.unit == Unit::Pack {
                cells.push((23, r.per_pack.to_string()))
            }
        }
        if let Some(litres) = m.litres {
            cells.extend([
                (16, format!("{litres:.6}")),
                (24, r.coats.to_string()),
                (25, r.coverage.to_string()),
            ]);
            if r.unit == Unit::Tin {
                cells.push((26, r.litres_per_tin.to_string()))
            }
        }
        append("Purchase", &cells);
    }
    append(
        "Tax",
        &[
            (1, format!("Tax {}%", p.pricing.tax)),
            (5, format!("{:.2}", estimate.tax)),
        ],
    );
    append(
        "Total",
        &[(1, "Total".into()), (5, format!("{:.2}", estimate.total()))],
    );
    list
}

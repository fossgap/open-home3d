use super::*;

// Keep fractional rates (e.g. paint sold by volume) without exposing
// floating point noise from currency conversion to a spreadsheet.
fn unit_price(value: f64) -> String {
    format!("{value:.8}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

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
const HEADERS: [&str; 45] = [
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
    "Currency",
    "Status",
    "Supplier",
    "Product URL",
    "Price checked UTC",
    "Already owned",
    "Purchased",
    "To buy",
    "Spent EUR",
    "Outstanding EUR",
    "Taxable",
    "Target EUR",
    "Budget remaining EUR",
    "Paid per unit EUR",
    "Units per EUR",
];
pub fn shopping(p: &Project) -> String {
    let money = &p.pricing.budget.exchange;
    let factor = money.factor();
    let estimate = p.budget_estimate();
    // Column positions remain stable. Only monetary headings change currency.
    let mut list = HEADERS
        .map(|label| match label {
            "Units per EUR" => label.into(),
            _ => label.replace("EUR", &money.code),
        })
        .join(",");
    list.push('\n');
    let mut append = |kind: &str, cells: &[(usize, String)]| {
        let mut row = [""; HEADERS.len()];
        row[6] = kind;
        row[30] = &money.code;
        for (i, s) in cells {
            row[*i] = s;
        }
        list.push_str(&row.join(","));
        list.push('\n');
    };
    for line in &estimate.lines {
        let mut order = vec![
            (5, format!("{:.2}", line.cost)),
            (17, format!("{:.6}", line.quantity)),
            (19, unit_price(line.price)),
            (31, line.label().into()),
            (32, quote(&line.source.supplier)),
            (33, quote(&line.source.url)),
            (34, quote(&line.source.checked)),
            (35, format!("{:.6}", line.owned)),
            (36, format!("{:.6}", line.bought)),
            (37, format!("{:.6}", line.needed())),
            (38, format!("{:.2}", line.paid)),
            (39, format!("{:.2}", line.outstanding())),
            (40, line.taxable.to_string()),
        ];
        let m = match &line.id {
            LineId::Object(id) => {
                let level = &p.levels[line.level.unwrap()];
                let [width, depth, height] = line.size.unwrap();
                if let Some(item) = level.item(*id)
                    && let Some(room) = level.rooms.iter().find(|r| r.contains(item.pos))
                {
                    order.push((7, quote(&room.name)));
                }
                order.extend([
                    (0, quote(&level.name)),
                    (1, quote(&line.name)),
                    (2, width.to_string()),
                    (3, depth.to_string()),
                    (4, height.to_string()),
                    (8, id.to_string()),
                    (18, "Item".into()),
                ]);
                append(if line.opening { "Opening" } else { "Furniture" }, &order);
                continue;
            }
            LineId::Expense(id) => {
                order.extend([
                    (1, quote(&line.name)),
                    (8, id.to_string()),
                    (18, "Unit".into()),
                ]);
                append("Expense", &order);
                continue;
            }
            LineId::Material(key) => &estimate.materials[key],
        };
        let r = &m.rate;
        let [red, green, blue] = m.surface.representative_color();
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
        cells.extend(order);
        if line.bought > 0. {
            let paid = p.pricing.budget.supplies[&m.order_key()].paid_price;
            cells.push((43, unit_price(paid * factor)));
        }
        cells.extend([
            (13, format!("{:.6}", m.area)),
            (14, r.waste.to_string()),
            (
                18,
                if m.surface.is_plank_floor() && r.unit == Unit::Tile {
                    "Plank"
                } else {
                    r.unit.label()
                }
                .into(),
            ),
            (
                if m.profile.is_some() { 29 } else { 20 },
                unit_price(r.labour * factor),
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
            (38, format!("{:.2}", estimate.paid_tax)),
            (39, format!("{:.2}", estimate.tax - estimate.paid_tax)),
        ],
    );
    append(
        "Total",
        &[
            (1, "Total".into()),
            (5, format!("{:.2}", estimate.total())),
            (38, format!("{:.2}", estimate.spent)),
            (39, format!("{:.2}", estimate.outstanding())),
            (
                41,
                estimate
                    .balance()
                    .map_or_else(String::new, |_| format!("{:.2}", estimate.target)),
            ),
            (
                42,
                estimate
                    .balance()
                    .map_or_else(String::new, |v| format!("{v:.2}")),
            ),
            (44, factor.to_string()),
        ],
    );
    list
}

//! Build the small, explicitly allowlisted description a retailer needs.
//! Neither the project, room names nor material/order keys cross the wire.
use super::*;

#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub product: Product,
    pub price: f64,
    pub supplier: String,
}

fn name(label: &str) -> String {
    label
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect()
}

fn finish(s: &Surface) -> String {
    let [r, g, b] = s.representative_color();
    format!("{} #{r:02X}{g:02X}{b:02X}", s.finish.label())
}

fn material(m: &Material) -> Product {
    let rate = &m.rate;
    let mut details = finish(&m.surface);
    if let Some([depth, height]) = m.profile {
        details.push_str(&format!(", profile {depth} x {height} mm"));
    }
    let piece = if m.surface.is_plank_floor() {
        "plank"
    } else {
        "tile"
    };
    if let Some(mm) = m.surface.product.as_ref().and_then(|p| p.thickness_mm) {
        details.push_str(&format!(", {mm} mm thick"));
    }
    let [w, h] = rate.tile;
    if w > 0. && h > 0. {
        details.push_str(&format!(", {piece} {w} x {h} mm"));
    }
    let unit = match rate.unit {
        Unit::SquareMetre => "m2",
        Unit::Metre => "m",
        Unit::Litre => "litre",
        Unit::Tile => piece,
        Unit::Pack => {
            details.push_str(&format!(", pack of {} {piece}s", rate.per_pack));
            "pack"
        }
        Unit::Tin => {
            details.push_str(&format!(", {} L per tin", rate.litres_per_tin));
            "tin"
        }
    };
    Product {
        name: name(&m.name),
        kind: m.work.label(),
        details,
        unit,
    }
}

pub(super) fn targets(
    home: &Project,
    summary: &Estimate,
    only_missing: bool,
) -> BTreeMap<LineId, Target> {
    let mut objects = BTreeMap::new();
    for level in &home.levels {
        for item in &level.items {
            // A custom name can omit the type of the original piece. Only
            // use known catalogue labels, never an asset ID or file path.
            let mut details = finish(&item.surface);
            if let Some(entry) = CATALOG.iter().find(|entry| entry.key == item.kind)
                && !entry.name.eq_ignore_ascii_case(&item.name)
            {
                details.push_str(&format!(", {}", entry.name));
            }
            objects.insert(item.id, ("Furniture", details));
        }
        for o in level.walls.iter().flat_map(|w| &w.openings) {
            let (kind, mut details) = match o.kind {
                OpeningKind::Passage => continue,
                OpeningKind::Window => ("Window", format!("{} rows", o.joinery.rows)),
                OpeningKind::Door => (
                    "Door",
                    format!("{:?}, glazed {}", o.joinery.style, o.joinery.glazed),
                ),
            };
            if let Some(s) = &o.finish {
                details.push_str(&format!(", {}", finish(s)));
            }
            objects.insert(o.id, (kind, details));
        }
    }
    let mut targets = BTreeMap::new();
    for line in &summary.lines {
        if line.status() != Status::Needed
            || !line.source.endpoint().is_empty()
            || (only_missing && line.price != 0.)
        {
            continue;
        }
        let product = match &line.id {
            LineId::Expense(_) => continue,
            LineId::Material(k) => material(&summary.materials[k]),
            LineId::Object(id) => {
                let (Some((kind, finish)), Some([w, d, h])) = (objects.get(id), line.size) else {
                    continue;
                };
                Product {
                    name: name(&line.name),
                    kind,
                    unit: "item",
                    details: format!("{w} x {d} x {h} mm (W x D x H), {finish}"),
                }
            }
        };
        if !product.name.is_empty() {
            targets.insert(
                line.id.clone(),
                Target {
                    product,
                    price: line.price / home.pricing.budget.exchange.factor(),
                    supplier: line.source.supplier.clone(),
                },
            );
        }
    }
    targets
}

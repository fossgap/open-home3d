//! Supply labelled facts to the optional advice model. Never pass the project,
//! asset names, notes, file paths or text from other storeys to the process.
use super::*;
use crate::estimate::cents;
use std::collections::BTreeMap;

const ROOMS: usize = 24;
const ITEMS: usize = 64;
const OPENINGS: usize = 16;

fn label(name: &str) -> String {
    // Limit untrusted labels and make sure one record occupies just one line.
    let text: String = name.chars().filter(|c| !c.is_control()).take(48).collect();
    format!("{text:?}")
}

fn material(s: &Surface) -> String {
    let [r, g, b] = s.color;
    format!("{} #{r:02X}{g:02X}{b:02X}", s.finish.label())
}

fn location(r: &Room, point: Point) -> String {
    let (a, b) = bounds(r.points.iter().copied()).unwrap_or_default();
    let part = (point - a) / (b - a).max(Point::ONE);
    let at = |t: f64| {
        if t < 0.33 {
            0
        } else if t > 0.67 {
            2
        } else {
            1
        }
    };
    let side = [
        ["upper left", "top", "upper right"],
        ["left", "centre", "right"],
        ["lower left", "bottom", "lower right"],
    ][at(part.y)][at(part.x)];
    format!("{side} of {}", label(&r.name))
}

fn content(i: &Item, owner: Option<&Room>) -> String {
    let mut line = format!("Item #{} {}", i.id, label(&i.name));
    if let Some(r) = owner {
        line.push_str(&format!(" in {}", location(r, i.pos)));
    }
    line.push_str(&format!(
        ". Width {:.0} mm, depth {:.0} mm, height {:.0} mm. Price EUR {:.2}. {}.",
        i.width,
        i.depth,
        i.height,
        cents(i.price),
        material(&i.surface)
    ));
    if i.locked {
        line.push_str(" Locked.");
    }
    line
}

fn floor(r: &Room, l: &Level, cuts: &ThroughCuts, stock: (usize, f64)) -> String {
    let (a, b) = bounds(r.points.iter().copied()).unwrap_or_default();
    let mut line = format!(
        "Room #{} {}. Overall spans {:.0} x {:.0} mm.",
        r.id,
        label(&r.name),
        b.x - a.x,
        b.y - a.y
    );
    if r.floor_hidden {
        line.push_str(" Floor hidden, excluded from area.");
    } else {
        line.push_str(&format!(
            " Net floor {:.2} m², {}.",
            cuts.room_area(l, r),
            material(&r.surface)
        ));
    }
    line.push_str(&format!(
        " {} items costing EUR {:.2} in total.",
        stock.0, stock.1
    ));
    line
}

fn opening(w: &Wall, o: &Opening, rooms: &[&Room]) -> String {
    let point = w.point(o.offset);
    let across = (w.point(o.offset + 0.5) - w.point(o.offset - 0.5))
        .perp()
        .normalize_or_zero()
        * (w.thickness * 0.5 + 5.);
    let sides: Vec<_> = [point + across, point - across]
        .into_iter()
        .filter_map(|p| rooms.iter().find(|r| r.contains(p)))
        .map(|r| location(r, point))
        .collect();
    let mut line = format!(
        "{} #{} on wall #{}. Width {:.0} mm, height {:.0} mm, sill {:.0} mm, price EUR {:.2}.",
        label(&o.label()),
        o.id,
        w.id,
        o.width,
        o.height,
        o.sill,
        cents(o.joinery.price)
    );
    if !sides.is_empty() {
        line.push(' ');
        line.push_str(&sides.join(" / "));
    }
    line
}

struct Brief {
    text: String,
    remaining: usize,
    omitted: bool,
}
impl Brief {
    fn add(&mut self, line: String) {
        if line.len() + 1 > self.remaining {
            self.omitted = true;
            return;
        }
        self.remaining -= line.len() + 1;
        self.text.push_str(&line);
        self.text.push('\n');
    }
    fn finish(mut self) -> String {
        if self.omitted {
            self.text
                .push_str("Partial list. The totals include unlisted entries.\n");
        }
        self.text
    }
}

fn check_cancel(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        Err("Stopped.".into())
    } else {
        Ok(())
    }
}

struct Inventory<'a> {
    owners: Vec<Option<&'a Room>>,
    counts: BTreeMap<Id, (usize, f64)>,
}

impl<'a> Inventory<'a> {
    // Attribute each item once. A smaller manually traced area may sit
    // inside a larger one. The order of the question must not affect prices.
    fn by_room(rooms: &[&'a Room], items: &[&Item], stop: &AtomicBool) -> Result<Self> {
        let mut placed = rooms.to_vec();
        placed.sort_by(|a, b| a.area().total_cmp(&b.area()).then_with(|| a.id.cmp(&b.id)));
        let bounds: Vec<_> = placed
            .iter()
            .map(|r| bounds(r.points.iter().copied()).unwrap_or_default())
            .collect();
        let mut counts = BTreeMap::<Id, (usize, f64)>::new();
        let mut owners = Vec::new();
        for (index, i) in items.iter().enumerate() {
            if index % 64 == 0 {
                check_cancel(stop)?;
            }
            let owner = placed
                .iter()
                .zip(&bounds)
                .filter(|(_, (a, b))| i.pos.cmpge(*a).all() && i.pos.cmple(*b).all())
                .map(|(r, _)| *r)
                .find(|r| r.contains(i.pos));
            if let Some(r) = owner {
                let stock = counts.entry(r.id).or_default();
                stock.0 += 1;
                stock.1 += cents(i.price);
            }
            if index < ITEMS {
                owners.push(owner);
            }
        }

        Ok(Self { counts, owners })
    }
}

impl LocalModel {
    pub(super) fn context(
        p: &Project,
        idx: usize,
        questions: &[&str],
        reserved: usize,
        selected: Option<Id>,
        stop: &AtomicBool,
    ) -> Result<String> {
        let l = p.levels.get(idx).ok_or("Unknown level")?;
        check_cancel(stop)?;
        // A follow-up such as “How wide is it?” may identify the item
        // only in an earlier question. Prefer matches in the newest turn.
        // Generated answers never influence which records we retrieve.
        let topics: Vec<_> = questions
            .iter()
            .map(|question| {
                let query = language::local::topic(question);
                let id = query
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .find_map(|s| (s[0] == "id").then(|| s[1].parse::<Id>().ok()).flatten());
                let words = format!(" {} ", language::normalize(question));
                (id, product(p, &query), room(l, &query, None), words)
            })
            .collect();
        let explicit = topics.iter().find_map(|(id, ..)| *id);
        let named_room = topics.iter().find_map(|(_, _, room, _)| *room);
        let relevance = |item: &Item| {
            let name = language::normalize(&item.name);
            let padded = format!(" {name} ");
            topics
                .iter()
                .enumerate()
                .find_map(|(index, (_, key, _, words))| {
                    let named = !name.trim().is_empty() && words.contains(&padded);
                    (named || key.is_some_and(|k| k == item.kind || k == item.library_key()))
                        .then_some((index, !named))
                })
                .unwrap_or((usize::MAX, true))
        };
        let matching = |item: &Item| relevance(item).0 != usize::MAX;
        let rank = |id| {
            if Some(id) == explicit {
                0
            } else if Some(id) == selected {
                1
            } else {
                2
            }
        };
        let mut items: Vec<_> = l.items.iter().collect();
        items.sort_by_cached_key(|i| {
            let (question, unnamed) = relevance(i);
            (
                rank(i.id),
                question,
                !named_room.is_some_and(|r| r.contains(i.pos)),
                unnamed,
            )
        });
        let anchor = items
            .first()
            .filter(|i| rank(i.id) < 2 || matching(i))
            .map(|i| i.pos);
        let mut rooms: Vec<_> = l.rooms.iter().collect();
        rooms.sort_by_cached_key(|r| {
            (
                rank(r.id),
                !named_room.is_some_and(|a| a.id == r.id),
                !anchor.is_some_and(|p| r.contains(p)),
            )
        });
        let mut openings: Vec<_> = l
            .walls
            .iter()
            .flat_map(|w| w.openings.iter().map(move |o| (w, o)))
            .collect();
        let focal = rooms
            .first()
            .filter(|r| rank(r.id) < 2 || named_room.is_some() || anchor.is_some())
            .copied();
        openings.sort_by_cached_key(|(w, o)| {
            (
                rank(o.id).min(rank(w.id)),
                !focal.is_some_and(|r| r.boundary.contains(&w.id)),
            )
        });
        // The byte budget bounds even a byte-level tokenization. Reserve space
        // in the 8192-token window for the prompt, chat markers and 420 tokens
        // of output. Never slice a record or UTF-8 code point.
        let mut brief = Brief {
            text: String::new(),
            remaining: 6800usize.saturating_sub(reserved),
            omitted: items.len() > ITEMS || rooms.len() > ROOMS || openings.len() > OPENINGS,
        };
        let cuts = p.construction_cuts(l);
        check_cancel(stop)?;
        let item_total = items.iter().map(|i| cents(i.price)).sum::<f64>();
        let opening_total = openings
            .iter()
            .map(|(_, o)| cents(o.joinery.price))
            .sum::<f64>();
        brief.add(format!(
            "Active floor: {} rooms, net floor {:.2} m². {} furniture items costing EUR {item_total:.2} (excluding openings). {} openings costing EUR {opening_total:.2}.",
            rooms.len(),cuts.level_area(l),items.len(),openings.len()
        ));
        if let Some(id) = selected.filter(|id| {
            l.item(*id).is_some()
                || l.wall(*id).is_some()
                || l.room(*id).is_some()
                || l.opening(*id).is_some()
        }) {
            brief.add(format!("Current selection #{}.", id));
        }
        if let Some(w) = explicit.or(selected).and_then(|id| l.wall(id)) {
            brief.add(format!(
                "Wall #{}. Length {:.0} mm, thickness {:.0} mm, height {:.0} to {:.0} mm. {}.",
                w.id,
                w.length(),
                w.thickness,
                w.height,
                w.end_height,
                material(&w.surface)
            ));
        }
        rooms.truncate(ROOMS);
        let Inventory { owners, counts } = Inventory::by_room(&rooms, &items, stop)?;
        let mut lines = Vec::new();
        for (i, owner) in items.into_iter().zip(owners) {
            let priority = if rank(i.id) < 2 {
                0
            } else if matching(i) {
                1
            } else if focal.is_some_and(|r| owner.is_some_and(|o| o.id == r.id)) {
                4
            } else {
                6
            };
            lines.push((priority, content(i, owner)));
        }
        for r in &rooms {
            check_cancel(stop)?;
            let priority = if rank(r.id) < 2 {
                0
            } else if focal.is_some_and(|a| a.id == r.id) {
                2
            } else {
                5
            };
            let stock = counts.get(&r.id).copied().unwrap_or_default();
            lines.push((priority, floor(r, l, &cuts, stock)));
        }
        for (w, o) in openings.into_iter().take(OPENINGS) {
            let priority = if rank(o.id).min(rank(w.id)) < 2 {
                0
            } else if focal.is_some_and(|r| r.boundary.contains(&w.id)) {
                3
            } else {
                7
            };
            lines.push((priority, opening(w, o, &rooms)));
        }
        lines.sort_by_key(|(priority, _)| *priority);
        for (_, line) in lines {
            brief.add(line);
        }
        Ok(brief.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(home: &Project, q: &str, id: Option<Id>) -> String {
        LocalModel::context(home, 0, &[q], q.len(), id, &AtomicBool::new(false)).unwrap()
    }
    #[test]
    fn costs_have_units_and_are_independent_of_position() {
        let p = Project::example();
        for question in [
            "What does the lounge sofa cost?",
            "Combien coûte le canapé ?",
            "¿Cuánto cuesta el sofá?",
            "Wie teuer ist das Sofa?",
            "Price of #23",
        ] {
            let reply = ask(&p, question, None);
            let record = reply.lines().nth(1).unwrap();
            assert!(
                record.contains("Item #23") && record.contains("Living & dining"),
                "{question} {record}"
            );
            assert!(record.contains("Width 2200 mm") && record.contains("Price EUR 920.00"));
            assert!(!record.contains("1850"));
        }
        let query = ask(&p, "Quelle est la superficie de la chambre ?", None);
        let room = query.lines().nth(1).unwrap();
        assert!(
            room.contains("Bedroom")
                && room.contains("12.44 m²")
                && room.contains("7 items costing EUR 1815.00"),
            "{room}"
        );
        assert!(query.contains("29 furniture items costing EUR 7881.00"));
        let selected = ask(&p, "How tall is it?", Some(12));
        assert!(selected.lines().nth(2).unwrap().contains("height 1400 mm"));
        assert!(ask(&p, "What is selected?", Some(2)).contains("Wall #2. Length 4800 mm"));
    }
    #[test]
    fn active_storey_area_deducts_shafts_without_sharing_other_storeys() {
        let mut p = Project::blank();
        Command::AddFloor {
            name: "Gallery".into(),
            points: rectangle(pt(4000., 3000.), pt(8000., 6000.), 0.).to_vec(),
        }
        .apply(&mut p, 0)
        .unwrap();
        p.add_level("Landing", 2600., Some(0)).unwrap();
        p.levels[1].storey.slab = 200.;
        p.add_item(0, "block", pt(2000., 2000.)).unwrap();
        let i = &mut p.levels[0].items[0];
        i.width = 2000.;
        i.depth = 2000.;
        i.height = 2450.;
        i.shaft = Some(ShaftProfile::default());
        i.name = "private lower floor label".into();
        let context = LocalModel::context(
            &p,
            1,
            &["What is the area?"],
            17,
            None,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(context.contains("44.00 m²"), "{context}");
        assert!(!context.contains("private lower floor label"));
    }
    #[test]
    fn long_lists_keep_queried_and_selected_items_without_truncating_records() {
        let mut p = Project::stress(1000);
        let last = p.levels[0].items.last_mut().unwrap();
        last.name = "会議用テーブル".into();
        let id = last.id;
        let reply = ask(&p, "Tell me about this furniture", Some(id));
        assert!(reply.lines().nth(2).unwrap().contains("会議用テーブル"));
        let q = format!("How tall is #{}? {}", id, "a".repeat(4000));
        let reply = ask(&p, &q, None);
        assert!(reply.lines().nth(1).unwrap().contains("会議用テーブル"));
        assert!(reply.len() + q.len() < 6900 && reply.contains("Partial list."));
        assert!(LocalModel::context(&p, 0, &["Who?"], 4, None, &AtomicBool::new(true)).is_err());
    }
}

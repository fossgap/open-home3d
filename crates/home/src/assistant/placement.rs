use super::*;
mod access;
pub(super) use access::walk_report;
mod layout;
pub(super) use layout::set_up;
mod run;

/// Report circulation problems for a complete proposal, including direct
/// dimensional edits that do not call the automatic placement search.
pub(super) fn circulation(
    base: &Level,
    next: &Level,
    changed: &[&Item],
    level: usize,
    stairs: &[Stairway],
) -> Vec<String> {
    if changed.is_empty()
        || changed.iter().any(|i| i.kind == "stairs")
        || base.walls != next.walls
        || base.layers[1].hidden
        || next.layers[1].hidden
    {
        return Vec::new();
    }
    base.rooms
        .iter()
        .filter(|r| changed.iter().any(|i| !i.walkable() && r.contains(i.pos)))
        .filter(|r| {
            access::Routes::new(base, r, level, stairs)
                .is_some_and(|routes| !routes.kept_in(next, r, level, stairs))
        })
        .map(|r| format!("Blocks a walking route in {}", r.name))
        .take(12)
        .collect()
}
pub(super) use run::kitchen;

/// A preferential sample is cheaper than an exhaustive walk over very large
/// houses. Always try wall-adjacent slots and exact anchors first.
fn slots(lo: f64, hi: f64, anchor: f64) -> Vec<f64> {
    let n = (((hi - lo) / 250.).ceil() as usize).clamp(1, 14);
    let mut v = vec![anchor.clamp(lo, hi), lo, hi, (lo + hi) / 2.];
    for i in 1..n {
        v.push(lo + (hi - lo) * i as f64 / n as f64)
    }
    v.sort_by(|a, b| (a - anchor).abs().total_cmp(&(b - anchor).abs()));
    v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    v
}
pub(super) fn facing(against: Point) -> f64 {
    if against == Point::Y {
        180.
    } else if against == Point::X {
        90.
    } else if against == -Point::X {
        270.
    } else {
        0.
    }
}
fn clear_entry(l: &Level, i: &Item) -> bool {
    if i.walkable() {
        return true;
    }
    l.walls.iter().filter(|w| !w.divider()).all(|w| {
        w.openings
            .iter()
            .filter(|o| o.kind != OpeningKind::Window)
            .all(|o| {
                let a = w.point(o.range().0);
                let b = w.point(o.range().1);
                let zone = rectangle((a + b) * 0.5, pt(o.width, 1700.), (b - a).to_angle());
                !i.occupies(&zone, 65., 1850.)
            })
    })
}
/// Search the surface in its own coordinate system. A rotated table can
/// carry an aligned object, with a second choice turned through 90 degrees.
pub(super) fn on_surface(
    l: &Level,
    room: &Room,
    mut item: Item,
    kind: Option<&str>,
    selection: Option<Id>,
    variant: usize,
) -> Result<(Point, f64)> {
    let mut surfaces: Vec<_> = l
        .items
        .iter()
        .filter(|s| {
            s.has_work_surface()
                && room.contains(s.pos)
                && kind.is_none_or(|k| k == s.kind || k == s.library_key())
        })
        .collect();
    surfaces.sort_by_key(|s| {
        let preferred = match item.kind.as_str() {
            "laptop" | "screen" | "task-lamp" | "printer" => {
                matches!(s.kind.as_str(), "desk" | "standing")
            }
            "vinyl" | "tv" => matches!(s.kind.as_str(), "console" | "sideboard"),
            "kettle" | "microwave" | "board" | "cooktop" | "toaster" | "espresso" => matches!(
                s.kind.as_str(),
                "counter" | "island" | "drawers-unit" | "worktop"
            ),
            "light" => s.kind == "nightstand",
            _ => true,
        };
        (Some(s.id) != selection, !preferred)
    });
    let offsets = [
        Point::ZERO,
        pt(-1., 0.),
        pt(1., 0.),
        pt(0., -1.),
        pt(0., 1.),
        pt(-1., -1.),
        pt(1., -1.),
        pt(-1., 1.),
        pt(1., 1.),
    ];
    for s in surfaces {
        for turn in [0., 90.] {
            item.angle = s.angle + turn;
            let fit = if turn == 0. {
                pt(item.width, item.depth)
            } else {
                pt(item.depth, item.width)
            };
            let space = (pt(s.width, s.depth) - fit) * 0.5;
            if space.min_element() < 0. {
                continue;
            }
            for offset in 0..offsets.len() {
                item.pos = s.pos
                    + rotate(
                        offsets[(offset + variant) % offsets.len()] * space * 0.91,
                        s.angle.to_radians(),
                    );
                if !s.supports(&item) {
                    continue;
                }
                item.elevation = l.drop_height(&item);
                if (item.elevation - s.height - s.elevation).abs() > 0.01
                    || item.elevation + item.height > l.ceiling_at(item.pos)
                {
                    continue;
                }
                if item.fits_room(room) && collisions(l, &item).is_empty() {
                    return Ok((item.pos, item.angle));
                }
            }
        }
    }
    Err(format!(
        "Place a table, desk or counter with clear space for {} first.",
        item.name
    ))
}
pub(super) fn find_slot(
    l: &Level,
    room: &Room,
    mut item: Item,
    variant: usize,
    against: Option<Point>,
    level: usize,
    stairs: &[Stairway],
) -> Result<(Point, f64)> {
    let (a, b) = bounds(room.points.iter().copied()).ok_or("Room has no interior")?;
    let center = (a + b) * 0.5;
    let (dir, side) = [
        (-Point::Y, 0.),
        (Point::X, 0.),
        (Point::Y, 0.),
        (-Point::X, 0.),
        (-Point::Y, 0.65),
    ][variant % 5];
    let wall = against.unwrap_or(dir);
    let mut target = center + ((b - a) * 0.5) * (wall + wall.perp() * side);
    let mut angle = facing(wall);
    if against.is_none()
        && let Some((at, turn)) = layout::aligned_slot(l, room, &item, variant, level, stairs)
    {
        return Ok((at, turn));
    }
    match item.kind.as_str() {
        "island" | "round" | "table" | "rug" | "coffee" | "office" if against.is_none() => {
            target = center + wall * (b - a) * 0.08;
            let partner = if item.kind == "coffee" {
                "sofa"
            } else if item.kind == "office" {
                "desk"
            } else {
                ""
            };
            if let Some(i) = l
                .items
                .iter()
                .find(|i| i.kind == partner && room.contains(i.pos))
            {
                angle = i.angle + if partner == "desk" { 180. } else { 0. };
                target = i.pos
                    + rotate(
                        pt(
                            0.,
                            (i.depth + item.depth) / 2.
                                + if partner == "desk" { 60. } else { 350. },
                        ),
                        angle.to_radians(),
                    );
            }
        }
        "lamp" | "plant" | "pot" | "nightstand" if against.is_none() => {
            target = center + (wall + wall.perp()) * (b - a) * 0.5
        }
        "console" | "chair" | "wardrobe" | "bookcase" if against.is_none() => {
            target = center - wall * (b - a) * 0.5;
            angle += 180.
        }
        _ => (),
    }
    let routes = access::Routes::new(l, room, level, stairs);
    let mut best = None;
    let mut best_score = f64::INFINITY;
    for rotation in [0., 90., -90., 180.] {
        if rotation != 0. && against.is_some() {
            break;
        }
        item.angle = (angle + rotation).rem_euclid(360.);
        let half = rotate(pt(item.width, item.depth), item.angle.to_radians()).abs() * 0.5
            + Point::splat(18.);
        let lo = a + half;
        let hi = b - half;
        if lo.x > hi.x || lo.y > hi.y {
            continue;
        }
        let xs = slots(lo.x, hi.x, target.x);
        let ys = slots(lo.y, hi.y, target.y);
        for &x in &xs {
            for &y in &ys {
                let at = pt(x, y);
                if against.is_some() && (at - target).dot(wall).abs() > item.depth * 0.5 + 21. {
                    continue;
                }
                let mut score = at.distance(target) + if rotation != 0. { 160. } else { 0. };
                if score >= best_score {
                    continue;
                }
                item.pos = at;
                if item.overhead() {
                    item.elevation = l.drop_height(&item);
                }
                if !item.fits_room(room)
                    || !clear_entry(l, &item)
                    || stairs.iter().any(|f| f.obstruction(level, &item).is_some())
                {
                    continue;
                }
                // Reject footprints and swings before ranking remaining options.
                if !access::usable(l, room, &item) || !collisions(l, &item).is_empty() {
                    continue;
                }
                if !item.walkable() {
                    for i in &l.items {
                        if i.id == item.id || i.walkable() {
                            continue;
                        }
                        let gap = at.distance(i.pos)
                            - (item.width.min(item.depth) + i.width.min(i.depth)) / 2.;
                        score += (430. - gap).max(0.) * 0.42;
                    }
                }
                if score < best_score && routes.as_ref().is_none_or(|r| r.preserves(&item)) {
                    best = Some((at, item.angle));
                    best_score = score
                }
            }
        }
    }
    best.ok_or_else(|| {
        format!(
            "No clear space for {} in {}. Try a smaller piece or another room.",
            item.name, room.name
        )
    })
}
pub(super) fn room_set(text: &str) -> &'static [&'static str] {
    if text.contains("bedroom") {
        &["bed", "nightstand", "wardrobe", "lamp", "pot"]
    } else if text.contains("bathroom") {
        &["bath", "basin", "toilet", "pot"]
    } else if text.contains("office") {
        &["desk", "office", "bookcase", "lamp", "plant"]
    } else if text.contains("kitchen") {
        &["sink", "stove", "counter", "fridge", "island"]
    } else if text.contains("dining") {
        &["table", "dining", "dining", "dining", "dining", "plant"]
    } else {
        &["sofa", "coffee", "console", "lamp", "chair", "plant"]
    }
}

/// Include tight fits that fall between the regular wall samples. Project
/// nearby fixed furniture onto the wall and try both sides of each obstacle
/// at the relevant depths of the cabinet bodies and their working spaces.
fn beside(
    out: &mut Vec<f64>,
    level: &Level,
    pattern: &[Item],
    origin: Point,
    axis: Point,
    lo: f64,
    hi: f64,
) {
    let normal = axis.perp();
    let local = |v: Point| pt((v - origin).dot(axis), (v - origin).dot(normal));
    let zones = pattern
        .iter()
        .flat_map(|i| std::iter::once(i.points()).chain(access::front(i, i)))
        .filter_map(|z| bounds(z.into_iter()))
        .collect::<Vec<_>>();
    let Some((_, end)) = bounds(zones.iter().map(|z| z.1)) else {
        return;
    };
    let mut additions = vec![];
    for item in level.items.iter().filter(|i| !i.walkable()) {
        let distance = local(item.pos).y;
        let radius = (item.width + item.depth) * 0.5;
        if distance < -radius || distance - radius > end.y {
            continue;
        }
        let Some((min, max)) = bounds(item.footprint().into_iter().map(local)) else {
            continue;
        };
        for &(from, to) in &zones {
            if min.y >= to.y || max.y <= from.y {
                continue;
            }
            for offset in [min.x - to.x - 2., max.x - from.x + 2.] {
                if (lo..=hi).contains(&offset) {
                    additions.push(offset)
                }
            }
        }
        if additions.len() > 96 {
            break;
        }
    }
    additions.sort_by(f64::total_cmp);
    additions.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    out.extend(additions);
}

/// Use actual floor patches while planning. Commands are still applied to
/// the original editable room. If a shaft divides it, search the larger side.
pub(super) fn planning_space(p: &Project, idx: usize) -> std::borrow::Cow<'_, Project> {
    use std::borrow::Cow;
    let l = &p.levels[idx];
    if !p
        .levels
        .iter()
        .any(|other| other.elevation < l.elevation && other.items.iter().any(|i| i.shaft.is_some()))
    {
        return Cow::Borrowed(p);
    }
    let cuts = p.construction_cuts(l);
    if !cuts.has_shafts(l) {
        return Cow::Borrowed(p);
    }
    let mut plan = p.clone();
    plan.levels[idx].rooms.retain_mut(|room| {
        let Some(main) = cuts
            .plates(l, room, false, &[])
            .into_iter()
            .max_by(|a, b| a.area().total_cmp(&b.area()))
        else {
            return false;
        };
        room.points = main.outer;
        room.voids = main.holes;
        true
    });
    Cow::Owned(plan)
}

/// Check the actual pose of each door against the other leaves. Adjacent
/// doors can share a sweep, but cannot occupy the same space at once.
pub(super) fn overlapping_panels(l: &Level) -> std::collections::BTreeSet<(Id, Id)> {
    use crate::footprint::Pad;
    let mut panels = vec![];
    for w in &l.walls {
        for o in &w.openings {
            if o.kind != OpeningKind::Door {
                continue;
            }
            for leaf in o.leaves(w) {
                let [a, b] = leaf.panel();
                if a.distance(b) < 1. {
                    continue;
                }
                let pad = Pad {
                    center: (a + b) * 0.5,
                    axis: (b - a).normalize_or_zero(),
                    half: pt(a.distance(b) * 0.5, 19.),
                    ellipse: false,
                };
                panels.push((a.x.min(b.x) - 19., a.x.max(b.x) + 19., o, pad));
            }
        }
    }
    panels.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut hits = std::collections::BTreeSet::new();
    for (i, &(_, end, a, pad)) in panels.iter().enumerate() {
        for &(start, _, b, other) in &panels[i + 1..] {
            if start >= end {
                break;
            }
            if a.id != b.id
                && a.sill < b.sill + b.height
                && b.sill < a.sill + a.height
                && pad.intersects(other)
            {
                hits.insert((a.id.min(b.id), a.id.max(b.id)));
                if hits.len() == 64 {
                    return hits;
                }
            }
        }
    }
    hits
}

/// A new wall or a reversed door can also obstruct an existing appliance.
/// Ignore unchanged problems in the original file.
pub(super) fn changed_walls(previous: &Level, l: &Level, moved: &[&Item], list: &mut Vec<String>) {
    let clashes = overlapping_panels(l);
    if !clashes.is_empty() {
        let old = overlapping_panels(previous);
        for (a, b) in clashes.difference(&old) {
            list.push(format!("Door panels {a} and {b} intersect. Check hinges, opening sides and open percentages."));
            if list.len() >= 12 {
                return;
            }
        }
    }
    let walls = l
        .walls
        .iter()
        .filter(|w| previous.wall(w.id) != Some(*w))
        .collect::<Vec<_>>();
    if walls.is_empty() {
        return;
    }
    let moved = moved
        .iter()
        .map(|i| i.id)
        .collect::<std::collections::HashSet<_>>();
    for item in &l.items {
        if moved.contains(&item.id) {
            continue;
        }
        let issues = geometry::wall_clearance(l, item, walls.iter().copied());
        if issues.is_empty() {
            continue;
        }
        let Some(old) = previous.item(item.id) else {
            continue;
        };
        let known = geometry::wall_clearance(
            previous,
            old,
            walls.iter().filter_map(|w| previous.wall(w.id)),
        );
        for issue in issues {
            if !known.contains(&issue) {
                list.push(format!("{} · {issue}", item.name));
                if list.len() >= 12 {
                    return;
                }
            }
        }
    }
}

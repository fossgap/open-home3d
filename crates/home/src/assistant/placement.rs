use super::*;
mod access;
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
        .filter(|r| {
            changed
                .iter()
                .any(|i| !i.walkable() && inside(i.pos, &r.points))
        })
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
    l.walls.iter().all(|w| {
        w.openings
            .iter()
            .filter(|o| o.kind != OpeningKind::Window)
            .all(|o| {
                let a = w.point(o.range().0);
                let b = w.point(o.range().1);
                let zone = rectangle((a + b) * 0.5, pt(o.width, 1700.), (b - a).to_angle());
                !i.intersects_rect(&zone)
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
                && inside(s.pos, &room.points)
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
                .find(|i| i.kind == partner && inside(i.pos, &room.points))
            {
                angle = i.angle;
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
pub(super) fn set_up(
    p: &Project,
    idx: usize,
    room: &Room,
    variant: usize,
    request: &str,
) -> Result<Vec<Command>> {
    let stairs = p.stair_links(false);
    let mut trial = p.clone();
    let mut result = vec![];
    let keys = room_set(request);
    let mut existing: Vec<_> = trial.levels[idx]
        .items
        .iter()
        .filter(|i| {
            keys.contains(&i.kind.as_str())
                && inside(i.pos, &room.points)
                && !i.locked
                && i.group.is_none()
        })
        .filter(|i| {
            !trial.levels[idx].items.iter().any(|other| {
                other.id != i.id
                    && other.elevation >= i.height + i.elevation - 2.
                    && i.contains(other.pos)
            })
        })
        .cloned()
        .collect();
    existing.sort_by_key(|i| keys.iter().position(|k| *k == i.kind).unwrap_or_default());
    if !existing.is_empty() {
        // Reposition in place to preserve custom dimensions, finishes, prices and IDs.
        let l = &mut trial.levels[idx];
        l.items.retain(|i| !existing.iter().any(|j| j.id == i.id));
        for mut i in existing {
            let (at, angle) = find_slot(l, room, i.clone(), variant, None, idx, &stairs)?;
            if at.distance(i.pos) > 0.01 {
                result.push(Command::Move {
                    id: i.id,
                    delta: at - i.pos,
                })
            }
            if (i.angle - angle).abs() > 0.01 {
                result.push(Command::Rotate {
                    id: i.id,
                    degrees: angle - i.angle,
                })
            }
            i.pos = at;
            i.angle = angle;
            l.items.push(i)
        }
    } else {
        for &key in keys {
            let item = catalog::make(key, 0, Point::ZERO).ok_or("Unknown template item")?;
            let slot = find_slot(&trial.levels[idx], room, item, variant, None, idx, &stairs);
            if let Ok((at, angle)) = slot {
                let c = Command::Place {
                    kind: key.into(),
                    at,
                    angle,
                };
                c.apply(&mut trial, idx)?;
                result.push(c);
            }
        }
    }
    if result.is_empty() {
        return Err(
            "No change for this layout. Choose a different variation or more space.".into(),
        );
    }
    Ok(result)
}

//! Plan the whole counter run before moving anything. A chair that blocks
//! the appliances may be rehomed, but fixed fittings and groups stay put.
use super::*;

fn movable(l: &Level, i: &Item) -> bool {
    !i.locked
        && i.group.is_none()
        && i.elevation < 65.
        && matches!(
            i.kind.as_str(),
            "chair" | "plant" | "lamp" | "pot" | "dining" | "stool" | "office"
        )
        && !l.items.iter().any(|j| {
            j.id != i.id && (j.elevation - i.elevation - i.height).abs() <= 2. && i.contains(j.pos)
        })
}

pub(in crate::assistant) fn kitchen(
    p: &Project,
    idx: usize,
    room: &Room,
    wall: Point,
    variant: usize,
    stop: &AtomicBool,
) -> Result<Vec<Command>> {
    let l = &p.levels[idx];
    let mut appliances: Vec<_> = l
        .items
        .iter()
        .filter(|i| {
            matches!(
                i.kind.as_str(),
                "counter"
                    | "sink"
                    | "stove"
                    | "fridge"
                    | "washer"
                    | "drawers-unit"
                    | "dishwasher"
                    | "double-fridge"
                    | "oven-tower"
                    | "pantry"
                    | "wine-fridge"
            ) && inside(i.pos, &room.points)
        })
        .cloned()
        .collect();
    if appliances.is_empty() {
        return Err("Add some kitchen cabinets or a sink first.".into());
    }
    if appliances.iter().any(|i| i.locked || i.group.is_some()) {
        return Err("Unlock and ungroup the kitchen pieces before moving them.".into());
    }
    let (a, b) = bounds(room.points.iter().copied()).ok_or("Room has no interior")?;
    let center = (a + b) * 0.5;
    let along = wall.perp();
    let line: f64 = appliances.iter().map(|i| i.width).sum();
    let unused = (b - a).dot(along).abs() - 40. - line;
    if unused < 0. {
        return Err("This wall is too short for the kitchen run.".into());
    }
    appliances.sort_by(|a, b| a.pos.dot(along).total_cmp(&b.pos.dot(along)));
    // Keep objects resting on a moving worktop in its local frame. A
    // locked object on that surface prevents the entire move.
    let mut cargo = Vec::new();
    for piece in &l.items {
        if appliances.iter().any(|a| a.id == piece.id) {
            continue;
        }
        if let Some(host) = appliances.iter().position(|a| {
            (a.elevation + a.height - piece.elevation).abs() < 0.01 && a.supports(piece)
        }) {
            if piece.locked || piece.group.is_some() {
                return Err("Unlock and ungroup the kitchen pieces before moving them.".into());
            }
            cargo.push((host, piece));
        }
    }
    let mut base = l.clone();
    base.items.retain(|i| {
        !appliances.iter().any(|j| j.id == i.id) && !cargo.iter().any(|(_, j)| j.id == i.id)
    });
    let stairs = p.stair_links(false);
    let angle = facing(wall);
    let mut candidates = Vec::new();
    let mut shifts = slots(-unused * 0.5, unused * 0.5, 0.);
    let origin = center + wall * ((b - a).dot(wall).abs() * 0.5 - 20.);
    let mut start = -line * 0.5;
    let mut pattern = appliances.clone();
    for r in &mut pattern {
        r.pos = pt(start + r.width * 0.5, r.depth * 0.5);
        r.angle = 0.;
        start += r.width;
    }
    beside(
        &mut shifts,
        &base,
        &pattern,
        origin,
        along,
        -unused * 0.5,
        unused * 0.5,
    );
    for shift in shifts {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let mut cursor = shift - line * 0.5;
        let mut run = appliances.clone();
        let mut fixed = base.clone();
        let mut moved = Vec::new();
        for r in &mut run {
            r.pos = center
                + wall * ((b - a).dot(wall).abs() * 0.5 - r.depth / 2. - 20.)
                + along * (cursor + r.width / 2.);
            cursor += r.width;
            r.angle = angle;
        }
        fixed.items.retain(|i| {
            if !i.walkable()
                && movable(l, i)
                && inside(i.pos, &room.points)
                && run
                    .iter()
                    .any(|r| r.overlaps_item(i) || !access::compatible(i, r))
            {
                moved.push(i.clone());
                false
            } else {
                true
            }
        });
        if moved.len() > 8
            || run.iter().any(|r| {
                !r.fits_room(room)
                    || !clear_entry(&fixed, r)
                    || !access::usable(&fixed, room, r)
                    || !clearance(&fixed, idx, r, &stairs).is_empty()
            })
        {
            continue;
        }
        // Prefer leaving other furniture undisturbed, then a centred run.
        candidates.push((moved.len(), shift.abs(), run, moved));
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    for (_, _, run, mut displaced) in candidates {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let mut trial = base.clone();
        trial
            .items
            .retain(|i| !displaced.iter().any(|j| j.id == i.id));
        if access::Routes::new(&trial, room, idx, &stairs).is_some_and(|r| !r.preserves_all(&run)) {
            continue;
        }
        let mut result = Vec::new();
        for (old, new) in appliances.iter().zip(&run) {
            result.push(Command::Move {
                id: new.id,
                delta: new.pos - old.pos,
            });
            result.push(Command::Rotate {
                id: new.id,
                degrees: new.angle - old.angle,
            });
        }
        for &(host, old) in &cargo {
            let from = &appliances[host];
            let to = &run[host];
            let mut item = old.clone();
            let turn = to.angle - from.angle;
            item.pos = to.pos + rotate(old.pos - from.pos, turn.to_radians());
            item.angle = (item.angle + turn).rem_euclid(360.);
            // Rotate first in case the support calculation at the new
            // position depends on the item's aspect ratio.
            if turn.abs() > 0.01 {
                result.push(Command::Rotate {
                    id: item.id,
                    degrees: turn,
                });
            }
            result.push(Command::Move {
                id: item.id,
                delta: item.pos - old.pos,
            });
            trial.items.push(item);
        }
        trial.items.extend(run);
        if cargo
            .iter()
            .any(|(_, i)| !clearance(&trial, idx, trial.item(i.id).unwrap(), &stairs).is_empty())
        {
            continue;
        }
        displaced.sort_by(|a, b| (b.width * b.depth).total_cmp(&(a.width * a.depth)));
        let mut possible = true;
        for mut i in displaced {
            let Ok((at, angle)) = find_slot(&trial, room, i.clone(), variant, None, idx, &stairs)
            else {
                possible = false;
                break;
            };
            result.push(Command::Move {
                id: i.id,
                delta: at - i.pos,
            });
            if (angle - i.angle).abs() > 0.01 {
                result.push(Command::Rotate {
                    id: i.id,
                    degrees: angle - i.angle,
                });
            }
            i.pos = at;
            i.angle = angle;
            trial.items.push(i);
        }
        if possible {
            return Ok(result);
        }
    }
    Err(
        "No clear kitchen run on that wall. Keep the doors and work area free or try another wall."
            .into(),
    )
}

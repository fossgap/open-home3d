//! Place related furniture together in the room's coordinate system.
//! The search never modifies the real floor or a saved piece. Existing
//! pieces return as move/rotate commands, additions as catalogue placements.
use super::*;
mod patterns;
mod search;
use patterns::role;
use search::{Pose, Search, preferred};

fn island(search: &Search, item: &Item) -> Option<Vec<Item>> {
    let mut poses = vec![];
    let run = search
        .level
        .items
        .iter()
        .filter(|i| {
            matches!(role(&i.kind), "sink" | "counter" | "stove")
                && inside(i.pos, &search.room.points)
        })
        .collect::<Vec<_>>();
    for &base in &run {
        let side = Point::from_angle(base.angle.to_radians());
        let normal = side.perp();
        let same = run
            .iter()
            .filter(|i| i.angle == base.angle && (i.pos - base.pos).dot(normal).abs() < 100.);
        let (mut lo, mut hi, mut depth) = (f64::INFINITY, f64::NEG_INFINITY, 0_f64);
        for i in same {
            let at = (i.pos - base.pos).dot(side);
            lo = lo.min(at - i.width * 0.5);
            hi = hi.max(at + i.width * 0.5);
            depth = depth.max((i.pos - base.pos).dot(normal) + i.depth * 0.5);
        }
        let middle = base.pos + side * ((hi + lo) * 0.5);
        for shift in [0., -180., 180., -360., 360., -560., 560.] {
            for aisle in [960., 850., 1080.] {
                let origin = middle + normal * (depth + aisle + item.depth * 0.5) + side * shift;
                if !inside(
                    origin + normal * (item.depth * 0.5 + 360.),
                    &search.room.points,
                ) {
                    continue;
                }
                poses.push(Pose {
                    origin,
                    angle: base.angle,
                });
            }
        }
        if poses.len() >= 160 {
            break;
        }
    }
    search.fit(&[flat(item)], poses)
}
fn flat(i: &Item) -> Item {
    let mut item = i.clone();
    item.angle = 0.;
    item.pos = Point::ZERO;
    item
}

/// Individual requests can use an existing desk, bed or table. Doors must
/// face the room, even when the wall itself is oblique.
pub(super) fn aligned_slot(
    level: &Level,
    room: &Room,
    i: &Item,
    variant: usize,
    index: usize,
    stairs: &[Stairway],
) -> Option<(Point, f64)> {
    let key = role(&i.kind);
    let at_wall = matches!(
        key,
        "desk"
            | "bed"
            | "sofa"
            | "wardrobe"
            | "bookcase"
            | "counter"
            | "sink"
            | "fridge"
            | "stove"
            | "washer"
            | "basin"
            | "bath"
            | "toilet"
            | "console"
            | "pantry"
            | "sideboard"
            | "dresser"
            | "oven-tower"
            | "dishwasher"
    );
    if !at_wall
        && !matches!(
            key,
            "island" | "dining" | "office" | "coffee" | "nightstand"
        )
    {
        return None;
    }
    let search = Search::new(level, room, variant, index, stairs);
    let found = if at_wall {
        let mut orientation = preferred(variant);
        if matches!(key, "console" | "wardrobe" | "bookcase") {
            orientation += 180.;
        }
        if key == "console"
            && let Some(s) = level
                .items
                .iter()
                .find(|j| role(&j.kind) == "sofa" && inside(j.pos, &room.points))
        {
            orientation = s.angle + 180.;
        }
        search.wall(&[flat(i)], orientation)
    } else if key == "island" {
        island(&search, i)
    } else {
        let poses = level
            .items
            .iter()
            .filter(|j| inside(j.pos, &room.points))
            .flat_map(|j| patterns::at_support(j, i, variant));
        search.fit(&[flat(i)], poses)
    }?;
    Some((found[0].pos, found[0].angle))
}

fn movable(l: &Level, i: &Item) -> bool {
    !i.locked
        && i.group.is_none()
        && i.elevation < 65.
        && !l.items.iter().any(|other| {
            other.id != i.id
                && (other.elevation - i.height - i.elevation).abs() <= 2.
                && i.contains(other.pos)
        })
}

/// Items that support something or belong to an existing group remain
/// available as fixed anchors. Never move a tabletop out from under a lamp.
fn inventory(p: &Project, idx: usize, room: &Room, request: &str) -> Result<(Level, Vec<Item>)> {
    let l = &p.levels[idx];
    let mut level = l.clone();
    let mut pool = Vec::new();
    let keys = room_set(request);
    let all = request.split_whitespace().any(|word| word == "rearrange");
    let mut missing = keys.to_vec();
    for i in l.items.iter().filter(|i| inside(i.pos, &room.points)) {
        let key = role(&i.kind);
        if let Some(pos) = missing.iter().position(|k| *k == key) {
            missing.remove(pos);
        }
        // Furnishing one area should not reorganize an entire gallery of
        // repeated objects. A request to rearrange uses every matching item.
        let need = keys.iter().filter(|&&s| s == key).count();
        if need > 0
            && (all
                || pool
                    .iter()
                    .filter(|other: &&Item| role(&other.kind) == key)
                    .count()
                    < need)
            && movable(l, i)
        {
            pool.push(i.clone());
        }
    }
    level.items.retain(|i| !pool.iter().any(|p| p.id == i.id));
    if !all {
        for (n, key) in missing.into_iter().enumerate() {
            pool.push(make(key, p.next_id + n as Id, Point::ZERO).ok_or("Unknown template item")?);
        }
    }
    pool.sort_by_key(|i| {
        keys.iter()
            .position(|&k| k == role(&i.kind))
            .unwrap_or(keys.len())
    });
    Ok((level, pool))
}

fn edits(p: &Project, index: usize, i: &Item, result: &mut Vec<Command>) {
    if let Some(prior) = p.levels[index].item(i.id) {
        if i.pos.distance(prior.pos) > 0.01 {
            result.push(Command::Move {
                id: i.id,
                delta: i.pos - prior.pos,
            });
        }
        let delta = (i.angle - prior.angle + 180.).rem_euclid(360.) - 180.;
        if delta.abs() > 0.01 {
            result.push(Command::Rotate {
                id: i.id,
                degrees: delta,
            })
        }
    } else {
        result.push(Command::Place {
            kind: i.kind.clone(),
            at: i.pos,
            angle: i.angle,
        });
    }
}

pub(in crate::assistant) fn set_up(
    p: &Project,
    idx: usize,
    room: &Room,
    variant: usize,
    request: &str,
    stop: &AtomicBool,
) -> Result<Vec<Command>> {
    let (mut level, mut pending) = inventory(p, idx, room, request)?;
    let stairs = p.stair_links(false);
    let mut result = Vec::new();
    while !pending.is_empty() {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let mut item = pending.remove(0);
        let patterns = patterns::related(&item, &pending, variant);
        let mut cluster = None;
        if !patterns.is_empty() {
            let search = Search::new(&level, room, variant, idx, &stairs);
            for pattern in patterns {
                if stop.load(Ordering::Relaxed) {
                    return Err("Stopped.".into());
                }
                cluster = if role(&item.kind) == "table" {
                    search.center(&pattern)
                } else {
                    search.wall(&pattern, preferred(variant))
                };
                if cluster.is_some() {
                    break;
                }
            }
        }
        let placed = if let Some(group) = cluster {
            pending.retain(|i| !group.iter().any(|g| g.id == i.id));
            group
        } else {
            // A companion without a usable place beside its primary piece
            // should not be added in an unrelated corner of the room.
            let paired = matches!(
                role(&item.kind),
                "office" | "dining" | "coffee" | "nightstand" | "island"
            );
            let slot = if paired && item.id >= p.next_id {
                aligned_slot(&level, room, &item, variant, idx, &stairs)
            } else {
                find_slot(&level, room, item.clone(), variant, None, idx, &stairs).ok()
            };
            let Some((at, angle)) = slot else {
                if item.id >= p.next_id {
                    continue;
                }
                return Err(format!(
                    "No clear space for {} in {}. Try a smaller piece or another room.",
                    item.name, room.name
                ));
            };
            item.pos = at;
            item.angle = angle;
            vec![item]
        };
        for i in placed {
            edits(p, idx, &i, &mut result);
            level.items.push(i);
        }
    }
    if result.is_empty() {
        return Err(
            "No change for this layout. Choose a different variation or more space.".into(),
        );
    }
    Ok(result)
}

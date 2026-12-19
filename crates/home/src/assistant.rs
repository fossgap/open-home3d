//! Offline intent inference and constrained layout search. Nothing is submitted
//! on a network. All results pass through the same review path as agent tools.
use crate::*;
mod inference;
mod language;
pub use inference::{Answer, LocalModel};
mod placement;
mod proposals;
mod storage_design;
use language::{Intent, direction, intent, normalize, numbers, paint, product, room, target};
pub use proposals::*;

pub const EXAMPLES: &[&str] = &[
    "Add a plant to the bedroom",
    "Paint the sofa sage",
    "Move the sofa 10 cm east",
    "Rotate the armchair 20 degrees",
    "Furnish the living room",
    "Apply Scandinavian style",
    "Draw a room 4 × 3 m",
];
fn choose<'a>(l: &'a Level, text: &str, selected: Option<Id>) -> Result<&'a Room> {
    room(l, text, selected)
        .or_else(|| l.rooms.iter().max_by(|a, b| a.area().total_cmp(&b.area())))
        .ok_or("Draw a room or choose a floor outline first.".into())
}
fn wall_paint(w: &Wall, room: Option<&Room>, color: Paint) -> Command {
    match room {
        Some(r) => Command::Finish {
            id: w.id,
            part: SurfacePart::Room(r.id),
            finish: None,
            color,
        },
        None => Command::Paint { id: w.id, color },
    }
}
fn style(l: &Level, text: &str, selected: Option<Id>) -> Result<Vec<Command>> {
    let (floor, wall, wood, fabric, accent) = if text.contains("industrial") {
        (
            [156, 149, 141],
            [203, 198, 193],
            [105, 76, 53],
            [88, 104, 111],
            [185, 101, 57],
        )
    } else if text.contains("scandinavian") {
        (
            [219, 191, 156],
            [245, 242, 235],
            [195, 157, 116],
            [135, 165, 162],
            [193, 119, 76],
        )
    } else if text.contains("minimalist") {
        (
            [223, 216, 198],
            [246, 244, 237],
            [180, 165, 143],
            [184, 187, 178],
            [66, 79, 79],
        )
    } else {
        return Err("Choose Scandinavian, industrial or minimalist style.".into());
    };
    let mut result = vec![];
    let chosen = room(l, text, selected);
    for r in &l.rooms {
        if chosen.is_none_or(|x| r.id == x.id) && l.editable(r.id).is_ok() {
            result.push(Command::Paint {
                id: r.id,
                color: floor,
            })
        }
    }
    for w in &l.walls {
        if chosen.is_none_or(|x| x.boundary.contains(&w.id)) && l.editable(w.id).is_ok() {
            result.push(wall_paint(w, chosen, wall))
        }
    }
    for i in &l.items {
        if chosen.is_some_and(|x| !inside(i.pos, &x.points))
            || l.editable(i.id).is_err()
            || i.surface.texture.is_some()
        {
            continue;
        }
        let color = match i.kind.as_str() {
            "chair" | "art" | "rug" => accent,
            "bed" | "sofa" | "single" | "office" | "dining" => fabric,
            "counter" | "island" | "wardrobe" | "sink" => wood,
            _ if i.surface.finish.timber() => wood,
            _ => continue,
        };
        result.push(Command::Paint { id: i.id, color })
    }
    Ok(result)
}
fn phrase(
    p: &Project,
    idx: usize,
    text: &str,
    variant: usize,
    selected: Option<Id>,
) -> Result<Vec<Command>> {
    let l = &p.levels[idx];
    let words: Vec<_> = text.split_whitespace().collect();
    let has = |s: &str| words.contains(&s);
    let (subject, support) = text
        .split_once(" on ")
        .map_or((text, None), |(a, b)| (a, product(p, b)));
    let kind = product(p, subject).or_else(|| product(p, text));
    let against = direction(&words);
    let cmd = match intent(&words)? {
        Intent::Add if has("room") && kind.is_none() && !has("door") && !has("window") => {
            let dims = numbers(&words, 1000.);
            let [w, d] = dims.as_slice() else {
                return Err(
                    "Give clear inside dimensions, for example “Draw a room 4 x 3 m”.".into(),
                );
            };
            if *w < 200. || *d < 200. {
                return Err("Use positive room dimensions of at least 200 mm.".into());
            }
            let a = if l.walls.is_empty() {
                Point::ZERO
            } else {
                let (a, b) = l.bounds();
                pt(b.x + 800., a.y)
            };
            Command::AddMeasuredRoom {
                a,
                clear: pt(*w, *d),
            }
        }
        Intent::Add if kind.is_none() && (has("door") || has("window")) => {
            let wall = selected
                .and_then(|id| l.wall(id))
                .ok_or("Select a wall before adding an opening.")?;
            let kind = if has("door") {
                OpeningKind::Door
            } else {
                OpeningKind::Window
            };
            let width = numbers(&words, 1.)
                .first()
                .copied()
                .unwrap_or(Opening::new(0, kind, 0.).width);
            Command::Open {
                wall: wall.id,
                kind,
                offset: wall.length() / 2.,
                width,
            }
        }
        Intent::Add => {
            let key =
                kind.ok_or("Name a library item, such as a sofa, desk, bed, island or plant.")?;
            let mut item = catalog::make(key, 0, Point::ZERO)
                .or_else(|| p.custom.iter().find(|i| i.library_key() == key).cloned())
                .ok_or("Missing catalogue entry")?;
            let r = choose(l, text, selected)?;
            let settings = if item.accepts_cabinet() {
                storage_design::prepare(&mut item, p.next_id, &words)?
            } else {
                vec![]
            };
            let (at, angle) = if item.tabletop() {
                placement::on_surface(l, r, item, support, selected, variant)?
            } else {
                placement::find_slot(l, r, item, variant, against, idx, &p.stair_links(false))?
            };
            let mut commands = vec![Command::Place {
                kind: key.into(),
                at,
                angle,
            }];
            commands.extend(settings);
            return Ok(commands);
        }
        Intent::Design => {
            return placement::set_up(p, idx, choose(l, text, selected)?, variant, text);
        }
        Intent::Style => return style(l, text, selected),
        Intent::Paint => {
            let color = paint(&words)?;
            if has("walls") {
                let r = room(l, text, selected);
                return Ok(l
                    .walls
                    .iter()
                    .filter(|w| r.is_none_or(|r| r.boundary.contains(&w.id)))
                    .map(|w| wall_paint(w, r, color))
                    .collect());
            }
            Command::Paint {
                id: target(p, l, text, selected)?,
                color,
            }
        }
        Intent::Rotate => {
            let id = target(p, l, text, selected)?;
            let degrees = numbers(&words, 1.).first().copied().unwrap_or(90.)
                * if has("left") || has("counterclockwise") {
                    -1.
                } else {
                    1.
                };
            Command::Rotate { id, degrees }
        }
        Intent::Resize => {
            let id = target(p, l, text, selected)?;
            let values = numbers(&words, 1.);
            let [width, depth, height] = values.as_slice() else {
                return Err(
                    "Give width, depth and height, for example “Resize the sofa 200 x 90 x 80 cm”."
                        .into(),
                );
            };
            Command::Resize {
                id,
                width: *width,
                depth: *depth,
                height: *height,
            }
        }
        Intent::Delete => Command::Delete {
            id: target(p, l, text, selected)?,
        },
        Intent::Move => {
            let dir = against.ok_or("Specify east, west, north or south.")?;
            if has("kitchen") && kind.is_none() {
                return placement::kitchen(p, idx, choose(l, text, selected)?, dir, variant);
            }
            let id = target(p, l, text, selected)?;
            if has("against") {
                let item = l
                    .item(id)
                    .ok_or("Select furniture to place against a wall.")?;
                let r = choose(l, text, Some(id))?;
                let mut empty = l.clone();
                empty.items.retain(|i| i.id != id);
                let (at, angle) = placement::find_slot(
                    &empty,
                    r,
                    item.clone(),
                    variant,
                    Some(dir),
                    idx,
                    &p.stair_links(false),
                )?;
                let mut changes = vec![Command::Move {
                    id,
                    delta: at - item.pos,
                }];
                if (angle - item.angle).abs() > 0.01 {
                    changes.push(Command::Rotate {
                        id,
                        degrees: angle - item.angle,
                    });
                }
                return Ok(changes);
            }
            let delta = dir
                * numbers(&words, 1.)
                    .first()
                    .copied()
                    .ok_or("Give a distance, for example “Move it 50 cm east”.")?;
            Command::Move { id, delta }
        }
    };
    Ok(vec![cmd])
}
pub fn suggest(
    p: &Project,
    level: usize,
    prompt: &str,
    variant: usize,
    selected: Option<Id>,
) -> Result<Vec<Command>> {
    if level >= p.levels.len() {
        return Err("Unknown level".into());
    }
    if prompt.len() > 64 * 1024 {
        return Err("Shorten this request to 64 KiB or less.".into());
    }
    if prompt.trim_start().starts_with('[') {
        let commands: Vec<Command> = serde_json::from_str(prompt).map_err(storage::err)?;
        p.preview(level, &commands)?;
        return Ok(commands);
    }
    let text = normalize(prompt);
    let mut draft = p.clone();
    let mut result = vec![];
    let mut clauses: Vec<String> = vec![];
    for clause in text.split(" and ").map(|s| s.trim_start_matches("then ")) {
        if storage_design::continuation(clause)
            && let Some(previous) = clauses.last_mut()
        {
            previous.push(' ');
            previous.push_str(clause);
        } else {
            clauses.push(clause.to_owned());
        }
    }
    for clause in clauses {
        let next = phrase(&draft, level, &clause, variant, selected)?;
        if result.len() + next.len() > 512 {
            return Err("Propose up to 512 edits at a time.".into());
        }
        draft = draft.preview(level, &next)?;
        result.extend(next)
    }
    check_placement(p, &draft, level)?;
    Ok(result)
}
/// AI suggestions must leave room for every changed piece. Manual commands
/// remain available for intentional combinations such as overlapping desks.
pub fn check_placement(before: &Project, after: &Project, level: usize) -> Result<()> {
    if let Some(first) = warnings(before, after, level).first() {
        return Err(format!(
            "No clear placement. {first}. Try another location or a smaller piece."
        ));
    }
    Ok(())
}
pub fn warnings(before: &Project, after: &Project, level: usize) -> Vec<String> {
    let l = &after.levels[level];
    let links = after.stair_links(false);
    l.items
        .iter()
        .filter(|i| {
            before.levels[level].item(i.id).is_none_or(|a| {
                a.pos != i.pos
                    || a.angle != i.angle
                    || a.width != i.width
                    || a.depth != i.depth
                    || a.height != i.height
                    || a.elevation != i.elevation
                    || a.construction != i.construction
            })
        })
        .flat_map(|i| {
            clearance(l, level, i, &links)
                .into_iter()
                .map(|issue| format!("{} · {issue}", i.name))
        })
        .take(12)
        .collect()
}

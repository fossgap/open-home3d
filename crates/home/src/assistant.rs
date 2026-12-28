//! Window-independent layout search, placement checks and the offline command
//! grammar used by scripts. No network or provider dependency lives here.
use crate::*;
use std::sync::atomic::{AtomicBool, Ordering};
mod floor;
mod language;
mod planner;
pub mod survey;
pub use floor::{Apartment, FloorPlan, PlanOpening, PlanRoom};
pub use planner::{Direction, Layout, LayoutPurpose, fit_furniture};
mod placement;
mod proposals;
mod scheme;
use scheme::style;
pub use scheme::*;
mod storage_design;
use language::{Intent, direction, intent, numbers, paint, product, room, target};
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
fn phrase(
    p: &Project,
    idx: usize,
    text: &str,
    variant: usize,
    selected: Option<Id>,
    stop: &AtomicBool,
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
                height: None,
                sill: None,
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
            let mut settings = storage_design::prepare(&mut item, p.next_id, &words)?;
            if let Ok(color) = paint(&subject.split_whitespace().collect::<Vec<_>>()) {
                settings.push(Command::Paint {
                    id: p.next_id,
                    color,
                });
            }
            let (at, angle) = if item.tabletop() {
                placement::on_surface(l, r, item, support, selected, variant)?
            } else {
                placement::find_slot(l, r, item, variant, against, idx, &p.stair_links(false))?
            };
            let mut commands = vec![Command::Place {
                elevation: None,
                kind: key.into(),
                at,
                angle,
            }];
            commands.extend(settings);
            return Ok(commands);
        }
        Intent::Design => {
            return placement::set_up(p, idx, choose(l, text, selected)?, variant, text, stop);
        }
        Intent::Style => return style(l, text, selected),
        Intent::Paint => {
            let color = paint(&words)?;
            if has("walls") {
                let r = language::wall_scope(l, &words, selected)?;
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
                return placement::kitchen(p, idx, choose(l, text, selected)?, dir, variant, stop);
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
    Ok(prepare(p, level, prompt, variant, selected, &AtomicBool::new(false))?.commands)
}

/// Result of validating a complete proposal against a private snapshot.
/// Reusing the preview avoids replaying the commands on the display thread.
pub struct Suggestion {
    pub commands: Vec<Command>,
    pub draft: Project,
    pub warnings: Vec<String>,
}
/// Interactive tools validate the whole cumulative draft against the untouched
/// document. Do not lose clearance checks when a provider makes several calls.
pub fn checked_preview(
    p: &Project,
    level: usize,
    commands: Vec<Command>,
    stop: &AtomicBool,
) -> Result<Suggestion> {
    if level >= p.levels.len() {
        return Err("Unknown level".into());
    }
    let draft = p.preview_while(level, &commands, || !stop.load(Ordering::Relaxed))?;
    check_placement(p, &draft, level)?;
    Ok(Suggestion {
        commands,
        draft,
        warnings: vec![],
    })
}

pub fn prepare(
    p: &Project,
    level: usize,
    prompt: &str,
    variant: usize,
    selected: Option<Id>,
    stop: &AtomicBool,
) -> Result<Suggestion> {
    let active = || !stop.load(Ordering::Relaxed);
    if !active() {
        return Err("Stopped.".into());
    }
    if level >= p.levels.len() {
        return Err("Unknown level".into());
    }
    if prompt.len() > 64 * 1024 {
        return Err("Shorten this request to 64 KiB or less.".into());
    }
    if prompt.trim_start().starts_with('[') {
        let commands: Vec<Command> = serde_json::from_str(prompt).map_err(storage::err)?;
        let draft = p.preview_while(level, &commands, active)?;
        let warnings = warnings(p, &draft, level);
        return Ok(Suggestion {
            commands,
            draft,
            warnings,
        });
    }
    if language::local::negated(prompt) {
        return Err(
            "Describe just the change to make. The suggest command cannot interpret negation."
                .into(),
        );
    }
    let clauses = language::instructions(prompt)?;
    sequence(p, level, &clauses, variant, selected, stop)
}
fn sequence(
    p: &Project,
    level: usize,
    clauses: &[language::Step],
    variant: usize,
    selected: Option<Id>,
    stop: &AtomicBool,
) -> Result<Suggestion> {
    let active = || !stop.load(Ordering::Relaxed);
    if level >= p.levels.len() {
        return Err("Unknown level".into());
    }
    let mut draft = p.clone();
    let mut result = vec![];
    let mut previous = selected;
    let mut shared_room = None;
    for (index, clause) in clauses.iter().enumerate() {
        // In "add two plants and a lamp to the bedroom" the location
        // belongs to the whole list. Explicit room names still take priority.
        if !clause.continued {
            shared_room = None;
            if clause.action == Some(Intent::Add)
                && clauses.get(index + 1).is_some_and(|s| s.continued)
            {
                shared_room = clauses[index..]
                    .iter()
                    .enumerate()
                    .take_while(|(i, s)| *i == 0 || s.continued)
                    .find_map(|(_, s)| room(&draft.levels[level], &s.text, None).map(|r| r.id));
            }
        }
        let focus = if clause
            .text
            .split_whitespace()
            .any(|w| matches!(w, "it" | "there"))
        {
            previous
        } else {
            shared_room.or(selected)
        };
        let start = draft.next_id;
        let first = result.len();
        for _ in 0..clause.count {
            if !active() {
                return Err("Stopped.".into());
            }
            let plan = placement::planning_space(&draft, level);
            let next = phrase(&plan, level, &clause.text, variant, focus, stop)?;
            if result.len() + next.len() > 512 {
                return Err("Propose up to 512 edits at a time.".into());
            }
            draft = draft.preview_while(level, &next, active)?;
            result.extend(next)
        }
        previous = language::focus(start, draft.next_id, &result[first..]);
    }
    check_placement(p, &draft, level)?;
    Ok(Suggestion {
        commands: result,
        draft,
        warnings: Vec::new(),
    })
}
/// AI suggestions must leave room for every changed piece. Manual commands
/// remain available for intentional combinations such as overlapping desks.
pub fn check_placement(before: &Project, after: &Project, level: usize) -> Result<()> {
    if let Some(first) = warnings(before, after, level).first() {
        // Some diagnostics already give specific recovery instructions.
        if first.ends_with('.') {
            return Err(first.clone());
        }
        return Err(format!(
            "No clear placement. {first}. Try another location or a smaller piece."
        ));
    }
    Ok(())
}
pub fn warnings(before: &Project, after: &Project, level: usize) -> Vec<String> {
    let base = placement::planning_space(before, level);
    let next = placement::planning_space(after, level);
    let cuts = after.construction_cuts(&after.levels[level]);
    let l = &next.levels[level];
    let links = after.stair_links(false);
    let changed = l
        .items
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
        .collect::<Vec<_>>();
    let previous = &before.levels[level];
    let walls_unchanged = !changed.is_empty() && previous.walls == l.walls;
    let mut list = changed
        .iter()
        .flat_map(|i| {
            let mut issues = cuts.clearance(&after.levels[level], level, i, &links);
            // Collision tests see the destination only. An edit can jump
            // clear over an exterior wall, or out of a floor with no walls.
            if walls_unchanged
                && let Some(old) = previous.item(i.id)
                && previous.rooms.iter().any(|r| r.contains(old.pos))
                && !l.rooms.iter().any(|r| r.contains(i.pos))
            {
                issues.push("Outside the floor plan".into());
            }
            issues
                .into_iter()
                .map(|issue| format!("{} · {issue}", i.name))
        })
        .take(12)
        .collect::<Vec<_>>();
    if !walls_unchanged && previous.walls != l.walls && list.len() < 12 {
        placement::changed_walls(previous, l, &changed, &mut list);
    }
    if list.len() < 12 {
        list.extend(placement::circulation(
            &base.levels[level],
            l,
            &changed,
            level,
            &links,
        ));
        list.truncate(12);
    }
    list
}

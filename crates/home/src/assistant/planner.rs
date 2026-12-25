//! Typed access to the placement solver. A provider identifies the room and
//! the task. Free-form model text is never interpreted as an edit.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    North,
    East,
    South,
    West,
}
impl Direction {
    fn vector(self) -> Point {
        match self {
            Self::North => -Point::Y,
            Self::East => Point::X,
            Self::South => Point::Y,
            Self::West => -Point::X,
        }
    }
}

/// Fit a custom piece using its real footprint before it is in the library.
/// The final placement checks run on the compiled asset with the whole draft.
pub fn fit_furniture(
    p: &Project,
    idx: usize,
    room: Id,
    size: [f64; 3],
    against: Option<Direction>,
) -> Result<(Point, f64)> {
    let l = p.levels.get(idx).ok_or("Unknown level.")?;
    if l.room(room).is_none() {
        return Err("Use a room ID on the active level.".into());
    }
    let home = placement::planning_space(p, idx);
    let l = &home.levels[idx];
    let r = l.room(room).ok_or("Use a room ID on the active level.")?;
    let mut item = make("block", 0, Point::ZERO).unwrap();
    [item.width, item.depth, item.height] = size;
    if !item.valid() {
        return Err("Invalid furniture dimensions.".into());
    }
    placement::find_slot(
        l,
        r,
        item,
        0,
        against.map(Direction::vector),
        idx,
        &home.stair_links(false),
    )
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPurpose {
    Living,
    Bedroom,
    Dining,
    Office,
    Bathroom,
    Kitchen,
}
impl LayoutPurpose {
    fn template(self) -> &'static str {
        match self {
            Self::Living => "living",
            Self::Bedroom => "bedroom",
            Self::Dining => "dining",
            Self::Office => "office",
            Self::Bathroom => "bathroom",
            Self::Kitchen => "kitchen",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "task", rename_all = "snake_case", deny_unknown_fields)]
pub enum Layout {
    Place {
        kind: String,
        direction: Option<Direction>,
        support: Option<Id>,
    },
    Kitchen {
        direction: Direction,
        #[serde(default)]
        island: bool,
    },
    Furnish {
        purpose: LayoutPurpose,
        #[serde(default)]
        existing_only: bool,
    },
    Style {
        style: String,
        #[serde(default)]
        colors_only: bool,
    },
}

impl Layout {
    /// Variant numbers are one-based in the external protocol.
    pub fn commands(
        &self,
        p: &Project,
        idx: usize,
        room: Id,
        variant: usize,
        stop: &AtomicBool,
    ) -> Result<Vec<Command>> {
        if !(1..=5).contains(&variant) {
            return Err("Use variant 1 to 5.".into());
        }
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let variant = variant - 1;
        if idx >= p.levels.len() {
            return Err("Unknown level".into());
        }
        let home = placement::planning_space(p, idx);
        let l = &home.levels[idx];
        let r = l.room(room).ok_or("Use a room ID on the active level.")?;
        match self {
            Self::Place {
                kind,
                direction,
                support,
            } => {
                let item = catalog::make(kind, 0, Point::ZERO)
                    .or_else(|| p.custom.iter().find(|i| i.library_key() == *kind).cloned())
                    .ok_or("Unknown kind. Check list_catalog for the exact key.")?;
                let (at, angle) = if item.tabletop() {
                    let kind = if let Some(id) = support {
                        let host = l
                            .item(*id)
                            .filter(|i| i.has_work_surface() && r.contains(i.pos))
                            .ok_or("Select a supporting surface in this room.")?;
                        Some(host.kind.as_str())
                    } else {
                        None
                    };
                    let pose = placement::on_surface(l, r, item, kind, *support, variant)?;
                    if let Some(id) = support
                        && !l.item(*id).is_some_and(|host| host.contains(pose.0))
                    {
                        return Err("The requested support has insufficient space.".into());
                    }
                    pose
                } else {
                    if support.is_some() {
                        return Err("This piece stands on the floor.".into());
                    }
                    placement::find_slot(
                        l,
                        r,
                        item,
                        variant,
                        direction.map(Direction::vector),
                        idx,
                        &home.stair_links(false),
                    )?
                };
                Ok(vec![Command::Place {
                    elevation: None,
                    kind: kind.clone(),
                    at,
                    angle,
                }])
            }
            Self::Kitchen { direction, island } => {
                let mut commands =
                    placement::kitchen(&home, idx, r, direction.vector(), variant, stop)?;
                if *island
                    && !l
                        .items
                        .iter()
                        .any(|i| i.kind == "island" && r.contains(i.pos))
                {
                    let moved =
                        p.preview_while(idx, &commands, || !stop.load(Ordering::Relaxed))?;
                    let add = Self::Place {
                        kind: "island".into(),
                        support: None,
                        direction: None,
                    };
                    commands.extend(add.commands(&moved, idx, room, variant + 1, stop)?);
                }
                Ok(commands)
            }
            Self::Furnish {
                purpose,
                existing_only,
            } => {
                let action = if *existing_only {
                    "rearrange"
                } else {
                    "furnish"
                };
                placement::set_up(
                    &home,
                    idx,
                    r,
                    variant,
                    &format!("{action} {}", purpose.template()),
                    stop,
                )
            }
            Self::Style { style, colors_only } => {
                let mut scheme = Style::parse(style)?.scheme();
                scheme.colors_only = *colors_only;
                Ok(scheme.edits(&p.levels[idx], Some(room))?.commands)
            }
        }
    }
}

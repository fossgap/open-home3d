use crate::*;
use serde::{Deserialize, Serialize};
mod clipboard;
pub use clipboard::Clipboard;
mod history;
mod selection;
use history::Step;

/// Motion recovered from a plan symbol, or provided by a design command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DoorSwing {
    pub flip: bool,
    pub right: bool,
    pub double: bool,
}

/// An opening on a wall created in the same command. Offsets are measured
/// from the start, so an imported run never has to predict allocated IDs.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WallCut {
    pub kind: OpeningKind,
    pub offset: f64,
    pub width: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing: Option<DoorSwing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sill: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    AddWall {
        a: Point,
        b: Point,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thickness: Option<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        openings: Vec<WallCut>,
    },
    /// Fitted cupboard or recess front, optionally with a fixed return.
    AddFront {
        a: Point,
        b: Point,
        width: f64,
        height: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thickness: Option<f64>,
        #[serde(default)]
        flip: bool,
        #[serde(default, skip_serializing_if = "Joinery::standard")]
        settings: Joinery,
    },
    AddRoom {
        a: Point,
        b: Point,
    },
    /// A signed pair of clear, inside dimensions from a centreline corner.
    AddMeasuredRoom {
        a: Point,
        clear: Point,
    },
    AddFloor {
        points: Vec<Point>,
        name: String,
    },
    SetFloorVisible {
        id: Id,
        visible: bool,
    },
    SetOutdoor {
        id: Id,
        outdoor: bool,
    },
    /// Change the level ceiling and keep flush-mounted fittings seated.
    /// Wall edits are opt-in and limited to the previous standard height.
    SetCeiling {
        height: f64,
        #[serde(default)]
        align_walls: bool,
    },
    PlanInfo {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        level_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        north: Option<f64>,
    },
    CutFloor {
        id: Id,
        points: Vec<Point>,
    },
    Open {
        wall: Id,
        kind: OpeningKind,
        offset: f64,
        width: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sill: Option<f64>,
    },
    /// One atomic replacement, so a change of sill, frame height and
    /// lower glazing never needs an invalid intermediate opening.
    SetOpening {
        id: Id,
        offset: f64,
        width: f64,
        height: f64,
        sill: f64,
        settings: Joinery,
        flip: bool,
    },
    Fit {
        id: Id,
        settings: Joinery,
        #[serde(default)]
        flip: bool,
    },
    Place {
        kind: String,
        at: Point,
        #[serde(default)]
        angle: f64,
        /// Bottom above the level in mm. Omit for the normal support/ceiling rules.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        elevation: Option<f64>,
    },
    /// Absolute position of one fixture. Keep its ID, pinned connections
    /// and existing height and orientation unless explicitly supplied.
    Position {
        id: Id,
        at: Point,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        elevation: Option<f64>,
    },
    /// An instance and its optional library entry form a single edit.
    BuildFurniture {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<Id>,
        design: std::sync::Arc<furniture::Design>,
        at: Point,
        #[serde(default)]
        angle: f64,
        #[serde(default)]
        catalogue: bool,
    },
    Move {
        id: Id,
        delta: Point,
    },
    Rotate {
        id: Id,
        degrees: f64,
    },
    Configure {
        id: Id,
        settings: Construction,
    },
    Resize {
        id: Id,
        width: f64,
        depth: f64,
        height: f64,
    },
    Paint {
        id: Id,
        color: Paint,
    },
    Finish {
        id: Id,
        #[serde(default)]
        part: SurfacePart,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finish: Option<Finish>,
        color: Paint,
    },
    PaintSide {
        id: Id,
        side: WallSide,
        color: Paint,
    },
    SaveLayout {
        id: Id,
        name: String,
    },
    RestoreLayout {
        id: Id,
        name: String,
        #[serde(default)]
        finishes: bool,
    },
    Rename {
        id: Id,
        name: String,
    },
    Delete {
        id: Id,
    },
    TileSize {
        id: Id,
        size: Point,
    },
    Cover {
        id: Id,
        #[serde(default)]
        part: SurfacePart,
        material: Box<Covering>,
    },
    FitVanity {
        id: Id,
        spec: Box<furniture::Vanity>,
    },
    Keynote {
        at: Point,
        code: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Paint>,
    },
    Reroute {
        id: Id,
        /// Interior vertices in absolute model coordinates, excluding pins.
        via: Vec<Point>,
    },
    Connect {
        name: String,
        system: Service,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Paint>,
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<Id>,
    },
    Note {
        at: Point,
        text: String,
        #[serde(default, skip_serializing_if = "LabelStyle::is_default")]
        style: LabelStyle,
        #[serde(default)]
        end: Option<Point>,
    },
}
impl Command {
    pub fn wall(a: Point, b: Point) -> Self {
        Self::AddWall {
            a,
            b,
            thickness: None,
            openings: Vec::new(),
        }
    }
    pub fn target(&self) -> Option<Id> {
        match self {
            Self::BuildFurniture { id, .. } => *id,
            Self::Open { wall, .. } => Some(*wall),
            Self::Position { id, .. }
            | Self::Move { id, .. }
            | Self::SetFloorVisible { id, .. }
            | Self::SetOutdoor { id, .. }
            | Self::TileSize { id, .. }
            | Self::Cover { id, .. }
            | Self::FitVanity { id, .. }
            | Self::CutFloor { id, .. }
            | Self::Fit { id, .. }
            | Self::SetOpening { id, .. }
            | Self::Rotate { id, .. }
            | Self::Configure { id, .. }
            | Self::Resize { id, .. }
            | Self::Paint { id, .. }
            | Self::PaintSide { id, .. }
            | Self::Finish { id, .. }
            | Self::Delete { id }
            | Self::SaveLayout { id, .. }
            | Self::RestoreLayout { id, .. }
            | Self::Reroute { id, .. }
            | Self::Rename { id, .. } => Some(*id),
            _ => None,
        }
    }
    pub fn apply(&self, p: &mut Project, level: usize) -> Result<Option<Id>> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        if let Some(id) = self.target() {
            if !matches!(
                self,
                Self::RestoreLayout {
                    finishes: false,
                    ..
                }
            ) {
                l.editable(id)?;
            }
        } else {
            let layer = match self {
                Self::BuildFurniture { .. } => 1,
                Self::Place { kind, .. } if p.fitting(kind).is_none() => 1,
                Self::Note { .. } | Self::Connect { .. } | Self::Keynote { .. } => 2,
                _ => 0,
            };
            if l.layers[layer].hidden || l.layers[layer].locked {
                return Err("Show and unlock the destination layer first".into());
            }
        }
        let mut selected = self.target();
        match self {
            Self::AddWall {
                a,
                b,
                thickness,
                openings,
            } => {
                if l.walls
                    .iter()
                    .any(|w| w.project(*a).1 < JOIN && w.project(*b).1 < JOIN && w.arc == 0.)
                {
                    return Err("There is already a wall here".into());
                }
                if openings.len() > 512 {
                    return Err("Use up to 512 openings per wall".into());
                }
                let id = p.id();
                let mut wall = Wall::new(id, *a, *b);
                wall.thickness = thickness.unwrap_or(THICKNESS);
                for cut in openings {
                    let mut o = Opening::new(p.id(), cut.kind, cut.offset);
                    o.width = cut.width;
                    o.height = cut.height.unwrap_or(o.height);
                    o.sill = cut.sill.unwrap_or(o.sill);
                    if let Some(s) = cut.swing {
                        if o.kind != OpeningKind::Door {
                            return Err("Only a door can have a swing direction.".into());
                        }
                        o.flip = s.flip;
                        o.joinery.right = s.right;
                        if s.double {
                            o.joinery.style = DoorStyle::Double;
                        }
                    }
                    wall.openings.push(o);
                }
                wall.validate()?;
                p.levels[level].walls.push(wall);
                p.detect_rooms(level)?;
                selected = Some(id);
            }
            Self::AddFront {
                a,
                b,
                width,
                height,
                thickness,
                flip,
                settings,
            } => {
                if l.walls
                    .iter()
                    .any(|w| w.project(*a).1 < JOIN && w.project(*b).1 < JOIN && w.arc == 0.)
                {
                    return Err("There is already a wall or fitted front here.".into());
                }
                let id = p.id();
                let mut wall = Wall::new(id, *a, *b);
                wall.fitted_front = true;
                wall.end_overlap = Some([0.; 2]);
                wall.baseboards = Box::new(Baseboards::none());
                wall.thickness = thickness.unwrap_or(50.);
                wall.height = *height;
                wall.end_height = *height;
                let offset = if settings.right {
                    wall.length() - width * 0.5
                } else {
                    width * 0.5
                };
                let mut door = Opening::new(p.id(), OpeningKind::Door, offset);
                door.width = *width;
                door.height = *height;
                door.joinery = settings.clone();
                door.flip = *flip;
                wall.openings.push(door);
                wall.validate()?;
                p.levels[level].walls.push(wall);
                selected = Some(id);
            }
            Self::AddRoom { a, b } => {
                p.room_rect(level, *a, *b)?;
                selected = p.levels[level]
                    .rooms
                    .iter()
                    .find(|r| r.contains((*a + *b) / 2.))
                    .map(|r| r.id);
            }
            Self::AddMeasuredRoom { a, clear } => {
                selected = Some(p.measured_room(level, *a, *clear)?);
            }
            Self::AddFloor { points, name } => {
                if points.len() > 4096 || !simple_polygon(points) {
                    return Err("Use a simple, non-crossing floor outline".into());
                }
                let id = p.id();
                p.levels[level]
                    .rooms
                    .push(Room::new(id, name.clone(), points.clone()));
                selected = Some(id)
            }
            Self::SetFloorVisible { id, visible } => {
                let room = p.levels[level]
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == *id)
                    .ok_or("Select a room or floor first.")?;
                room.floor_hidden = !visible;
            }
            Self::SetOutdoor { id, outdoor } => {
                let room = p.levels[level]
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == *id)
                    .ok_or("Select a room or floor first.")?;
                room.outdoor = *outdoor;
            }
            Self::SetCeiling {
                height,
                align_walls,
            } => {
                p.levels[level] = l.with_ceiling_height(*height, *align_walls)?;
            }
            Self::PlanInfo {
                project,
                level_name,
                north,
            } => {
                if project
                    .iter()
                    .chain(level_name)
                    .any(|s| s.trim().is_empty() || s.len() > 256)
                    || north.is_some_and(|x| !(-360.0..=360.0).contains(&x))
                {
                    return Err("Use non-empty titles up to 256 bytes and a north angle between -360 and 360 degrees.".into());
                }
                if let Some(name) = project {
                    p.name = name.trim().into();
                }
                if let Some(name) = level_name {
                    p.levels[level].name = name.trim().into();
                }
                if let Some(angle) = north {
                    p.sun.north = *angle;
                }
            }
            Self::CutFloor { id, points } => {
                let room = l.room(*id).ok_or("Select a room or floor first.")?;
                if !room.accepts_void(points) {
                    return Err(
                        "Keep the cutout inside the floor and clear of other openings.".into(),
                    );
                }
                if p.stair_links(false).iter().any(|f| {
                    (f.bottom_room == *id || f.top_room == *id)
                        && !geometry::disjoint(&f.outline, points)
                }) {
                    return Err("Keep the cutout clear of the stairway.".into());
                }
                p.levels[level]
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == *id)
                    .unwrap()
                    .voids
                    .push(points.clone());
            }
            Self::Open {
                wall,
                kind,
                offset,
                width,
                height,
                sill,
            } => {
                let id = p.id();
                let w = p.levels[level]
                    .walls
                    .iter_mut()
                    .find(|w| w.id == *wall)
                    .ok_or("Choose a wall first")?;
                let mut o = Opening::new(id, *kind, *offset);
                o.width = *width;
                o.height = height.unwrap_or(o.height);
                o.sill = sill.unwrap_or(o.sill);
                w.openings.push(o);
                w.validate()?;
                selected = Some(id)
            }
            Self::Fit { id, settings, flip }
            | Self::SetOpening {
                id, settings, flip, ..
            } => {
                if let Self::SetOpening { offset, width, .. } = self {
                    let (wall, old) = l.opening(*id).ok_or("Select a door, window or passage.")?;
                    if wall.divider() || old.source.is_some() {
                        return Err("Keep open boundaries and imported frames unchanged.".into());
                    }
                    if wall.arc == 0.
                        && (*offset != old.offset || *width != old.width)
                        && wall.junctions(&l.walls).iter().any(|(a, b)| {
                            offset - width / 2. < b - 0.001 && offset + width / 2. > a + 0.001
                        })
                    {
                        return Err(format!("Opening {id} would cross a wall junction."));
                    }
                }
                let (wall, index) = p.levels[level]
                    .walls
                    .iter_mut()
                    .find_map(|wall| {
                        let index = wall.openings.iter().position(|o| o.id == *id)?;
                        Some((wall, index))
                    })
                    .ok_or("Select a door, window or passage.")?;
                let mut o = wall.openings[index].clone();
                if let Self::SetOpening {
                    offset,
                    width,
                    height,
                    sill,
                    ..
                } = self
                {
                    o.offset = *offset;
                    o.width = *width;
                    o.height = *height;
                    o.sill = *sill;
                }
                let mut settings = settings.clone();
                if o.kind == OpeningKind::Window && !settings.original {
                    settings.glazed = false;
                    if settings.sash == WindowSash::Fixed {
                        settings.right = false;
                    }
                    if settings.open == 0 {
                        settings.open = 100;
                    }
                }
                if !settings.valid(o.kind) {
                    let hint = match o.kind {
                        OpeningKind::Window => {
                            "Use sash fixed, casement or tilt_turn. Omit door style, opening percentage and glazed. Use 1–8 rows and 0–8 columns."
                        }
                        OpeningKind::Door => {
                            "Use style hinged, double, sliding or folding, 0–100 percent opening, 1–8 rows and 0–8 columns. Omit window sash and fixed_lower."
                        }
                        OpeningKind::Passage => {
                            "A passage has no door leaf, sash or roller shutter."
                        }
                    };
                    return Err(format!("Opening {id} is a {:?}. {hint}", o.kind));
                }
                o.joinery = settings;
                o.flip = *flip;
                let prior_top = (wall.height, wall.end_height);
                // A fitted cupboard front contains its own frame. A change
                // of a full-height front must clear an overhead beam too.
                if wall.fitted_front
                    && wall.openings.len() == 1
                    && wall.openings[index].height == wall.height
                    && wall.height == wall.end_height
                    && o.sill == 0.
                {
                    wall.height = o.height;
                    wall.end_height = o.height;
                }
                let old = std::mem::replace(&mut wall.openings[index], o);
                if let Err(why) = wall.validate() {
                    (wall.height, wall.end_height) = prior_top;
                    wall.openings[index] = old;
                    return Err(why);
                }
                selected = Some(*id);
            }
            Self::BuildFurniture {
                id,
                design,
                at,
                angle,
                catalogue,
            } => {
                selected = Some(design.apply(p, level, *id, *at, *angle, *catalogue)?);
            }
            Self::Place {
                kind,
                at,
                angle,
                elevation,
            } => {
                if p.fitting(kind).is_some() {
                    if elevation.is_some() {
                        return Err(
                            "Use the opening sill to set a wall fitting's elevation.".into()
                        );
                    }
                    return p.place_fitting(level, kind, *at, *angle).map(Some);
                }
                if elevation.is_some_and(|h| !(0.0..=50_000.).contains(&h)) {
                    return Err("Furniture elevation must be between 0 and 50000 mm.".into());
                }
                let id = p.add_item(level, kind, *at)?;
                let l = &mut p.levels[level];
                l.items.last_mut().unwrap().angle = *angle;
                let height = elevation.unwrap_or_else(|| l.drop_height(l.items.last().unwrap()));
                l.items.last_mut().unwrap().elevation = height;
                selected = Some(id)
            }
            Self::Position {
                id,
                at,
                angle,
                elevation,
            } => {
                let item = p.levels[level]
                    .items
                    .iter_mut()
                    .find(|i| i.id == *id)
                    .ok_or("Select an installed item.")?;
                if item.group.is_some() {
                    return Err("Move the whole group or ungroup the item first.".into());
                }
                if !valid(*at)
                    || elevation.is_some_and(|z| !(0. ..=50000.).contains(&z))
                    || angle.is_some_and(|a| !a.is_finite())
                {
                    return Err("Check the fixture position, angle and bottom elevation.".into());
                }
                item.pos = *at;
                if let Some(angle) = angle {
                    item.angle = angle.rem_euclid(360.);
                }
                if let Some(z) = elevation {
                    item.elevation = *z;
                }
                selected = Some(*id);
            }
            Self::Move { id, delta } => {
                if l.wall(*id).is_some() {
                    p.move_wall(level, *id, *delta, None)?
                } else if let Some((w, o)) = l.opening(*id) {
                    let offset = w.project(w.point(o.offset) + *delta).0;
                    let (wall_id, width, wall_len) = (w.id, o.width, w.length());
                    let w = p.levels[level]
                        .walls
                        .iter_mut()
                        .find(|w| w.id == wall_id)
                        .unwrap();
                    w.openings.iter_mut().find(|o| o.id == *id).unwrap().offset =
                        offset.clamp(width / 2., wall_len - width / 2.);
                    w.validate()?;
                } else if let Some(item) = l.item(*id) {
                    let group = item.group;
                    let moved_height = l.moved_height(item, *delta);
                    for i in p.levels[level]
                        .items
                        .iter_mut()
                        .filter(|i| i.id == *id || group.is_some() && group == i.group)
                    {
                        if i.locked {
                            return Err("A group member is locked".into());
                        }
                        i.pos += *delta;
                        if i.id == *id {
                            i.elevation = moved_height;
                        }
                    }
                } else if let Some(n) = p.levels[level].notes.iter_mut().find(|n| n.id == *id) {
                    n.pos += *delta;
                    if let Some(link) = &mut n.connection {
                        link.from = None;
                        link.to = None;
                    }
                    if let Some(e) = &mut n.end {
                        *e += *delta
                    }
                } else if let Some(r) = p.levels[level].rooms.iter_mut().find(|r| r.id == *id) {
                    if !r.boundary.is_empty() {
                        return Err("Move a boundary wall to resize this room".into());
                    }
                    for pt in r.vertices_mut() {
                        *pt += *delta
                    }
                }
            }
            Self::Rotate { id, degrees } if l.notes.iter().any(|n| n.id == *id) => {
                p.rotate_selection(level, &[*id], *degrees)?;
            }
            Self::Rotate { id, degrees } => {
                let i = l.item(*id).ok_or("Select a piece of furniture to rotate")?;
                let (group, center) = (i.group, i.pos);
                for i in p.levels[level]
                    .items
                    .iter_mut()
                    .filter(|i| i.id == *id || group.is_some() && i.group == group)
                {
                    if i.locked {
                        return Err("A group member is locked".into());
                    }
                    i.angle = (i.angle + degrees).rem_euclid(360.);
                    i.pos = center + rotate(i.pos - center, degrees.to_radians());
                }
            }
            Self::Configure { id, settings } => {
                let item = p.levels[level]
                    .items
                    .iter_mut()
                    .find(|i| i.id == *id)
                    .ok_or("Select a piece to configure")?;
                item.configure(settings.clone())?;
            }
            Self::Resize {
                id,
                width,
                depth,
                height,
            } => {
                let item = p.levels[level]
                    .items
                    .iter_mut()
                    .find(|i| i.id == *id)
                    .ok_or("Resize applies to furniture. Use set_opening or adjust_openings for a door or window.")?;
                item.width = *width;
                item.depth = *depth;
                item.height = *height;
            }
            Self::Paint { id, color } => {
                let l = &mut p.levels[level];
                let surface = l.surface_mut(*id).ok_or("Choose a paintable object")?;
                surface.color = *color;
                if let Some(w) = l.walls.iter_mut().find(|w| w.id == *id) {
                    for face in l
                        .rooms
                        .iter_mut()
                        .filter_map(|r| r.wall_finishes.get_mut(id))
                    {
                        face.color = *color;
                    }
                    for face in w.left.iter_mut().chain(&mut w.right) {
                        face.color = *color;
                    }
                }
            }
            Self::Finish {
                id,
                part,
                finish,
                color,
            } => {
                if finish.is_none() {
                    let tint = match part {
                        SurfacePart::Main => Some(Self::Paint {
                            id: *id,
                            color: *color,
                        }),
                        SurfacePart::Left | SurfacePart::Right => Some(Self::PaintSide {
                            id: *id,
                            side: if *part == SurfacePart::Left {
                                WallSide::Left
                            } else {
                                WallSide::Right
                            },
                            color: *color,
                        }),
                        _ => None,
                    };
                    if let Some(cmd) = tint {
                        return cmd.apply(p, level);
                    }
                }
                let l = &mut p.levels[level];
                let surface = match finish {
                    Some(finish) => Surface::new(*color, *finish),
                    None => {
                        let mut value = l
                            .surface_part(*id, *part)
                            .ok_or("Select a matching surface first.")?
                            .clone();
                        value.color = *color;
                        value
                    }
                };
                l.set_surface_part(*id, *part, surface)?;
            }
            Self::PaintSide { id, side, color } => {
                let l = &mut p.levels[level];
                let wall = l
                    .walls
                    .iter_mut()
                    .find(|w| w.id == *id)
                    .ok_or("Select a wall to paint its side.")?;
                let mut surface = wall.face(*side).clone();
                surface.color = *color;
                wall.set_face(*side, Some(surface));
                for r in &mut l.rooms {
                    if r.wall_finishes.contains_key(id) && wall.room_side(r) == *side {
                        r.wall_finishes.get_mut(id).unwrap().color = *color;
                    }
                }
            }
            Self::SaveLayout { id, name } => p.save_layout(level, *id, name)?,
            Self::RestoreLayout { id, name, finishes } => {
                *p = p.with_layout(level, *id, name, *finishes)?
            }
            Self::Rename { id, name } => {
                let l = &mut p.levels[level];
                if let Some(i) = l.items.iter_mut().find(|i| i.id == *id) {
                    i.name = name.clone()
                } else if let Some(r) = l.rooms.iter_mut().find(|r| r.id == *id) {
                    r.name = name.clone()
                } else if let Some(n) = l.notes.iter_mut().find(|n| n.id == *id) {
                    n.text = name.clone()
                } else {
                    return Err("This object has no label".into());
                }
            }
            Self::Delete { id } => {
                if l.room(*id).is_some_and(|r| !r.boundary.is_empty()) {
                    return Err("Remove a boundary wall to open this room".into());
                }
                let wall = l.wall(*id).is_some();
                let l = &mut p.levels[level];
                l.items.retain(|i| i.id != *id);
                l.walls.retain(|w| w.id != *id);
                l.notes.retain(|n| n.id != *id);
                l.rooms.retain(|r| r.id != *id);
                for w in &mut l.walls {
                    w.openings.retain(|o| o.id != *id)
                }
                if wall {
                    p.detect_rooms(level)?
                }
                selected = None
            }
            Self::TileSize { id, size } => {
                let surface = &mut p.levels[level]
                    .rooms
                    .iter_mut()
                    .find(|r| r.id == *id)
                    .ok_or("Select a floor first.")?
                    .surface;
                surface.set_piece_size(size.to_array())?;
            }
            Self::Cover { id, part, material } => {
                if let SurfacePart::Room(room) = *part {
                    l.editable(room)?;
                    if l.wall(*id).is_some_and(|w| w.divider() || w.fitted_front) {
                        return Err("Select a solid wall in this room.".into());
                    }
                }
                l.surface_part(*id, *part)
                    .ok_or("Select a matching surface before applying the product.")?;
                let surface = material.surface(p)?;
                p.levels[level].set_surface_part(*id, *part, surface)?;
            }
            Self::FitVanity { id, spec } => spec.apply(p, level, *id)?,
            Self::Keynote {
                at,
                code,
                text,
                color,
            } => {
                if !valid(*at)
                    || code.trim().is_empty()
                    || code.chars().count() > 6
                    || code.chars().any(char::is_control)
                    || text.trim().is_empty()
                    || text.chars().count() > 160
                {
                    return Err("Supply a 1–6 character reference code and a description up to 160 characters.".into());
                }
                let id = p.id();
                p.levels[level].notes.push(Note {
                    id,
                    pos: *at,
                    hidden: false,
                    text: text.trim().to_owned(),
                    end: None,
                    connection: None,
                    code: Some(code.trim().to_owned()),
                    style: LabelStyle {
                        color: color.unwrap_or([124, 74, 134]),
                        size: 7,
                        ..Default::default()
                    },
                });
                selected = Some(id)
            }
            Self::Reroute { id, via } => {
                let index = l
                    .notes
                    .iter()
                    .position(|n| n.id == *id && n.connection.is_some())
                    .ok_or("Choose a service line.")?;
                let path = l.notes[index].path(l);
                let a = path[0];
                let b = path[path.len() - 1];
                if via.len() > 32
                    || via.iter().any(|&v| !valid(v))
                    || std::iter::once(&a)
                        .chain(via)
                        .zip(via.iter().chain([&b]))
                        .any(|(x, y)| x.distance(*y) < 0.01)
                {
                    return Err("Supply up to 32 bends without repeated consecutive points.".into());
                }
                // Rebase on today's endpoints. The stored coordinates can
                // predate a move of either pinned fixture.
                let note = &mut p.levels[level].notes[index];
                note.pos = a;
                note.end = Some(b);
                note.connection.as_mut().unwrap().via = via.iter().map(|&v| v - a).collect();
            }
            Self::Connect {
                name,
                system,
                color,
                points,
                from,
                to,
            } => {
                if !(2..=34).contains(&points.len())
                    || name.trim().is_empty()
                    || name.len() > 180
                    || points.iter().any(|&v| !valid(v))
                    || points.windows(2).any(|p| p[0].distance(p[1]) < 0.01)
                {
                    return Err(
                        "Supply a connection name and 2–34 distinct consecutive points.".into(),
                    );
                }
                for id in from.iter().chain(to) {
                    if l.item(*id).is_none() {
                        return Err(format!("Missing fixture {id} on this floor."));
                    }
                }
                let id = p.id();
                let pos = points[0];
                p.levels[level].notes.push(Note {
                    id,
                    pos,
                    hidden: false,
                    text: name.trim().to_owned(),
                    style: LabelStyle::default(),
                    end: points.last().copied(),
                    code: None,
                    connection: Some(Connection {
                        system: *system,
                        color: *color,
                        via: points[1..points.len() - 1]
                            .iter()
                            .map(|v| *v - pos)
                            .collect(),
                        from: *from,
                        to: *to,
                    }),
                });
                selected = Some(id)
            }
            Self::Note {
                at,
                text,
                style,
                end,
            } => {
                if !style.valid() {
                    return Err("Invalid annotation".into());
                }
                let id = p.id();
                p.levels[level].notes.push(Note {
                    connection: None,
                    code: None,
                    id,
                    hidden: false,
                    pos: *at,
                    text: text.clone(),
                    style: style.clone(),
                    end: *end,
                });
                selected = Some(id)
            }
        }
        Ok(selected)
    }
}
impl Level {
    pub fn surface_mut(&mut self, id: Id) -> Option<&mut Surface> {
        for w in &mut self.walls {
            if w.id == id {
                return Some(&mut w.surface);
            }
            if let Some(o) = w.openings.iter_mut().find(|o| o.id == id) {
                return Some(o.finish_mut());
            }
        }
        if let Some(r) = self.rooms.iter_mut().find(|w| w.id == id) {
            Some(&mut r.surface)
        } else {
            self.items
                .iter_mut()
                .find(|w| w.id == id)
                .map(|w| &mut w.surface)
        }
    }
}
impl Project {
    pub fn preview(&self, level: usize, commands: &[Command]) -> Result<Self> {
        self.preview_while(level, commands, || true)
    }

    pub(crate) fn preview_while(
        &self,
        level: usize,
        commands: &[Command],
        active: impl Fn() -> bool,
    ) -> Result<Self> {
        if commands.is_empty() || commands.len() > 512 {
            return Err("A proposal must contain 1 to 512 edits".into());
        }
        let mut draft = self.clone();
        for (index, command) in commands.iter().enumerate() {
            if !active() {
                return Err("Stopped.".into());
            }
            command
                .apply(&mut draft, level)
                .map_err(|e| format!("Edit {} failed. {e}", index + 1))?;
            draft.validate()?;
        }
        storage::check_space(&draft)?;
        Ok(draft)
    }
    pub fn group(&mut self, level: usize, ids: &[Id], join: bool) -> Result<()> {
        if ids.is_empty() || join && ids.len() < 2 {
            return Err("Select two or more furnishings with Shift".into());
        }
        let group = join.then(|| self.id());
        let l = &mut self.levels[level];
        for &id in ids {
            l.editable(id)?;
            l.items
                .iter_mut()
                .find(|i| i.id == id)
                .ok_or("Only furniture can be grouped")?
                .group = group;
        }
        Ok(())
    }
    pub fn align(&mut self, level: usize, ids: &[Id], column: bool) -> Result<()> {
        let l = &mut self.levels[level];
        let anchor = l
            .item(*ids.first().ok_or("Select furniture first")?)
            .ok_or("Select furniture first")?
            .pos;
        for &id in ids {
            l.editable(id)?;
            let i = l
                .items
                .iter_mut()
                .find(|i| i.id == id)
                .ok_or("Only furniture can be aligned")?;
            if column {
                i.pos.x = anchor.x
            } else {
                i.pos.y = anchor.y
            }
        }
        Ok(())
    }
    pub fn add_level(&mut self, name: &str, elevation: f64, copy: Option<usize>) -> Result<usize> {
        if let Some(idx) = copy {
            let l = self.levels.get(idx).ok_or("No such level")?.clone();
            return self.duplicate_floor(l, name, elevation);
        }
        let l = Level::new(self.id(), name, elevation);
        self.levels.push(l);
        Ok(self.levels.len() - 1)
    }
}
#[derive(Clone)]
struct Entry {
    bound: usize,
    project: Project,
    label: String,
    version: u64,
}
/// Reversible changes share asset data through Arc. Invalid drafts never reach either stack.
pub struct History {
    head: Entry,
    past: Vec<Step>,
    future: Vec<Step>,
    saved: Option<u64>,
    sequence: u64,
}
impl History {
    pub fn new(project: Project) -> Self {
        Self {
            head: Entry {
                bound: usize::MAX,
                project,
                label: "Opened".into(),
                version: 0,
            },
            past: vec![],
            future: vec![],
            saved: Some(0),
            sequence: 0,
        }
    }
    pub fn project(&self) -> &Project {
        &self.head.project
    }
    pub fn revision(&self) -> u64 {
        self.head.version
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.revision())
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.revision())
    }
    pub fn mark_unsaved(&mut self) {
        self.saved = None
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo_label(&self) -> &str {
        &self.head.label
    }
    pub fn revisions(&self) -> impl Iterator<Item = (u64, &str)> {
        self.past
            .iter()
            .map(|e| (e.version, e.label.as_str()))
            .chain(std::iter::once((
                self.head.version,
                self.head.label.as_str(),
            )))
            .rev()
    }
    pub fn restore(&mut self, revision: u64) -> Result<()> {
        self.commit("Restore version", self.snapshot(revision)?)
    }
    pub fn revision_count(&self) -> usize {
        self.past.len() + 1
    }
    pub fn snapshot(&self, revision: u64) -> Result<Project> {
        if self.head.version == revision {
            return Ok(self.head.project.clone());
        }
        let mut target = self.head.clone();
        for step in self.past.iter().rev() {
            step.clone().exchange(&mut target);
            if target.version == revision {
                return Ok(target.project);
            }
        }
        Err("Unknown revision".into())
    }
    pub fn commit(&mut self, label: &str, draft: Project) -> Result<()> {
        draft.validate()?;
        self.record(label, draft)
    }
    fn record(&mut self, label: &str, draft: Project) -> Result<()> {
        if draft == self.head.project {
            return Ok(());
        }
        let previous = std::mem::replace(
            &mut self.head,
            Entry {
                project: draft,
                label: label.into(),
                version: self.sequence + 1,
                bound: usize::MAX,
            },
        );
        let mut step = Step::between(previous, &self.head.project);
        match step.check_size(&self.head.project) {
            Ok(size) => self.head.bound = size,
            Err(e) => {
                step.exchange(&mut self.head);
                return Err(e);
            }
        }
        self.sequence += 1;
        self.past.push(step);
        self.future.clear();
        Ok(())
    }
    pub fn amend(&mut self, label: &str, draft: Project) -> Result<()> {
        if self.head.label != label
            || self.saved == Some(self.head.version)
            || self.can_redo()
            || !self.can_undo()
        {
            return self.commit(label, draft);
        }
        draft.validate()?;
        if draft == self.head.project {
            return Ok(());
        }
        let mut before = self.past.pop().unwrap();
        before.exchange(&mut self.head);
        if let Err(message) = self.record(label, draft) {
            before.exchange(&mut self.head);
            self.past.push(before);
            return Err(message);
        }
        Ok(())
    }
    pub fn change<T>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut Project) -> Result<T>,
    ) -> Result<T> {
        let mut draft = self.head.project.clone();
        let result = edit(&mut draft)?;
        self.commit(label, draft)?;
        Ok(result)
    }
    pub fn execute(&mut self, level: usize, command: Command) -> Result<Option<Id>> {
        let name = match command {
            Command::AddWall { .. } => "Draw wall",
            Command::AddFront { .. } => "Fitted front",
            Command::AddRoom { .. } | Command::AddMeasuredRoom { .. } => "Draw room",
            Command::AddFloor { .. } => "Draw floor",
            Command::CutFloor { .. } => "Cut floor",
            Command::SetFloorVisible { .. } => "Show floor",
            Command::SetOutdoor { .. } => "Outdoor area",
            Command::SetCeiling { .. } => "Ceiling height",
            Command::PlanInfo { .. } => "Plan details",
            Command::Place { .. } => "Add furniture",
            Command::BuildFurniture { .. } => "Build furniture",
            Command::Open { .. } => "Cut opening",
            Command::Fit { .. } | Command::SetOpening { .. } => "Change opening",
            Command::Position { .. } | Command::Move { .. } => "Move",
            Command::Configure { .. } => "Configure",
            Command::Resize { .. } => "Resize",
            Command::Rotate { .. } => "Rotate",
            Command::Delete { .. } => "Delete",
            Command::Paint { .. } | Command::PaintSide { .. } => "Paint",
            Command::Finish { .. } => "Change finish",
            Command::SaveLayout { .. } => "Save layout",
            Command::RestoreLayout { .. } => "Apply layout",
            Command::Rename { .. } => "Rename",
            Command::Note { .. } => "Annotate",
            Command::Connect { .. } => "Connect fixtures",
            Command::Reroute { .. } => "Adjust service line",
            Command::TileSize { .. } => "Tile size",
            Command::Cover { .. } => "Change finish",
            Command::FitVanity { .. } => "Fit vanity",
            Command::Keynote { .. } => "Technical reference",
        };
        self.change(name, |p| command.apply(p, level))
    }
    pub fn undo(&mut self) -> bool {
        if let Some(mut e) = self.past.pop() {
            e.exchange(&mut self.head);
            self.future.push(e);
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(mut e) = self.future.pop() {
            e.exchange(&mut self.head);
            self.past.push(e);
            true
        } else {
            false
        }
    }
}

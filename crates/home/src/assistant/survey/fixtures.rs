//! Place dimensioned fixtures in one checked transaction. A wall reference
//! describes the back of the fitting and is independent of drawing order.
use super::super::floor::Builder;
use super::*;

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum RoomRef {
    Id(Id),
    Name(String),
}
impl RoomRef {
    fn resolve<'a>(&self, l: &'a Level) -> Result<&'a Room> {
        match self {
            Self::Id(id) => l.room(*id).ok_or_else(|| format!("Unknown room id {id}.")),
            Self::Name(name) => {
                let mut rooms = l
                    .rooms
                    .iter()
                    .filter(|r| r.name.trim().to_lowercase() == name.trim().to_lowercase());
                let room = rooms
                    .next()
                    .ok_or_else(|| format!("No room called {name}. Use get_project for its ID."))?;
                if rooms.next().is_some() {
                    return Err(format!(
                        "More than one room is named {name}. Specify its ID."
                    ));
                }
                Ok(room)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Side {
    North,
    South,
    East,
    West,
    Nearest,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
enum Back {
    Id(Id),
    Side(Side),
}
impl Back {
    fn accepts(self, w: &Wall, front: Point) -> bool {
        match self {
            Self::Id(id) => w.id == id,
            Self::Side(Side::Nearest) => true,
            Self::Side(s) => {
                front.dot(match s {
                    Side::North => Point::Y,
                    Side::South => -Point::Y,
                    Side::East => -Point::X,
                    Side::West => Point::X,
                    Side::Nearest => unreachable!(),
                }) + 1e-8
                    >= std::f64::consts::FRAC_1_SQRT_2
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fitting {
    id: Option<Id>,
    #[serde(default)]
    kind: String,
    name: Option<String>,
    at: Option<Point>,
    #[serde(default)]
    ceiling: bool,
    #[serde(default)]
    span_room: bool,
    room: Option<RoomRef>,
    wall: Option<Back>,
    front_of: Option<Id>,
    size: Option<[f64; 3]>,
    angle: Option<f64>,
    gap: Option<f64>,
    elevation: Option<f64>,
    center_height: Option<f64>,
    adjust: Option<f64>,
    finish: Option<Finish>,
    color: Option<Paint>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixtures {
    #[serde(default)]
    frame: Frame,
    room: Option<RoomRef>,
    items: Vec<Fitting>,
}

#[derive(Clone, Copy)]
struct Mount {
    pos: Point,
    axis: Point,
    wall: Option<Id>,
}

/// Fit a rectangular ceiling element to both sides of the actual room.
/// Clip each boundary edge to the entire strip, including recesses and
/// holes between the two long sides. A centreline alone can overrun a mitre.
fn span_room(room: &Room, mount: &mut Mount, item: &mut Item) -> Result<()> {
    if !item.ceiling_drop() || room.ceiling.is_none() || room.outdoor || room.slope != 0. {
        return Err(
            "Use span_room for a soffit or downstand beam below a flat interior ceiling.".into(),
        );
    }
    let at = mount.pos;
    if !room.contains(at) {
        return Err("Place the beam centre inside the selected room.".into());
    }
    let half = item.depth * 0.5;
    let local = |p: Point| pt(mount.axis.dot(p - at), mount.axis.perp_dot(p - at));
    let mut lo = f64::NEG_INFINITY;
    let mut hi = f64::INFINITY;
    for (a, b) in room.edges() {
        let (mut a, mut b) = (local(a), local(b));
        if a.y > b.y {
            std::mem::swap(&mut a, &mut b);
        }
        if b.y <= -half + 0.001 || a.y >= half - 0.001 {
            continue;
        }
        let x_at = |y: f64| a.lerp(b, (y - a.y) / (b.y - a.y)).x;
        let x = if a.y < -half { x_at(-half) } else { a.x };
        let y = if b.y > half { x_at(half) } else { b.x };
        if x.max(y) < 0. {
            lo = lo.max(x.max(y));
        } else if x.min(y) > 0. {
            hi = hi.min(x.min(y));
        } else {
            return Err(
                "The beam crosses the boundary here. Check its width and wall side.".into(),
            );
        }
    }
    if !lo.is_finite() || !hi.is_finite() || hi - lo < 10.5 {
        return Err("No clear span at this point.".into());
    }
    mount.pos = at + mount.axis * ((lo + hi) * 0.5);
    item.width = hi - lo - 0.2;
    Ok(())
}

fn mounted(
    l: &Level,
    room: Option<&Room>,
    back: Back,
    at: Point,
    depth: f64,
    gap: f64,
) -> Result<Mount> {
    let mut best = None;
    for w in &l.walls {
        if w.arc.abs() > 0.001
            || w.openings
                .iter()
                .any(|o| o.kind == OpeningKind::Passage && o.width >= w.length() - 0.5)
        {
            continue;
        }
        let (along, dist) = w.project(at);
        if dist > depth + w.thickness * 0.5 + 1000. {
            continue;
        }
        let centre = w.point(along);
        for sign in [1., -1.] {
            let axis = (w.b - w.a).normalize() * sign;
            let front = axis.perp();
            if !back.accepts(w, front) {
                continue;
            }
            let edge = centre + front * (w.thickness * 0.5);
            let pos = edge + front * (depth * 0.5 + gap);
            if let Some(r) = room {
                // Inset the test point a little at a corner. A plate can be
                // measured on the axis itself, including on the reverse face.
                if !r.contains(pos)
                    && !r.contains(edge + front * 25.)
                    && ![-1., 1.].iter().any(|&s| r.contains(pos + axis * s * 150.))
                {
                    continue;
                }
            } else if front.dot(at - centre) < -0.1 {
                continue;
            }
            let score = pos.distance(at);
            if best.as_ref().is_none_or(|(d, _)| score < *d) {
                best = Some((
                    score,
                    Mount {
                        pos,
                        axis,
                        wall: Some(w.id),
                    },
                ));
            }
        }
    }
    best.map(|(_, m)| m).ok_or_else(|| {
        "No matching wall near the symbol. Check the room, side and sheet registration.".into()
    })
}

fn size(item: &Item) -> [f64; 3] {
    [item.width, item.depth, item.height]
}
fn plate(k: &str) -> bool {
    matches!(
        k,
        "outlet"
            | "outlet-strip"
            | "switch"
            | "data-outlet"
            | "cable-outlet"
            | "hob-outlet"
            | "shutter-feed"
            | "wall-light-point"
    )
}

fn panel_device(item: &Item) -> bool {
    item.faceplate() || matches!(item.kind.as_str(), "thermostat" | "doorbell")
}
fn supports_controls(item: &Item) -> bool {
    matches!(item.kind.as_str(), "panel-cabinet" | "chase") && item.model.is_none()
}
fn within_height(panel: &Item, device: &Item) -> bool {
    device.elevation >= panel.elevation - 0.01
        && device.elevation + device.height <= panel.elevation + panel.height + 0.01
}

/// Only suggest a face when the control is already parallel, in front of
/// it and vertically contained. A nearby appliance is not a mounting plate.
pub(super) fn panel_gap(l: &Level, device: &Item) -> Option<(Id, f64, f64)> {
    if !panel_device(device) {
        return None;
    }
    let right = rotate(Point::X, device.angle.to_radians());
    l.items
        .iter()
        .filter(|p| supports_controls(p) && within_height(p, device))
        .filter_map(|p| {
            let axis = rotate(Point::X, p.angle.to_radians());
            let delta = device.pos - p.pos;
            if right.dot(axis) < 0.99999 || delta.dot(axis).abs() > p.width * 0.5 {
                return None;
            }
            let overhang = delta.dot(axis).abs() + (device.width - p.width) * 0.5;
            let gap = delta.dot(axis.perp()) - (device.depth + p.depth) * 0.5;
            (-0.01..=60.)
                .contains(&gap)
                .then_some((p.id, gap, overhang.max(0.)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|&(_, gap, overhang)| gap > 1. || overhang > 1.)
}

impl Fitting {
    fn candidate(&self, level: &Level, at: Point) -> Result<Item> {
        let mut item = if let Some(id) = self.id {
            level.editable(id)?;
            let previous = level.item(id).ok_or("Choose a placed fixture ID.")?;
            if !self.kind.is_empty() && previous.kind != self.kind {
                return Err("Omit kind when moving an existing fixture.".into());
            }
            if previous.group.is_some() {
                return Err("Move the whole group or ungroup the item first.".into());
            }
            previous.clone()
        } else {
            catalog::make(&self.kind, 0, at).ok_or_else(|| {
                format!(
                    "Supply an existing ID or a catalogue kind. Unknown kind {}.",
                    self.kind
                )
            })?
        };
        let kind = item.kind.as_str();
        let defaults = match kind {
            _ if self.id.is_some() => size(&item),
            "outlet" | "switch" => [82., 10., 82.],
            "outlet-strip" => [235., 10., 82.],
            "chase" | "downpipe" => [item.width, item.depth, level.ceiling_at(at)],
            _ => size(&item),
        };
        [item.width, item.depth, item.height] = self.size.unwrap_or(defaults);
        if let Some(name) = &self.name {
            if name.trim().is_empty() || name.len() > 160 {
                return Err("Use a short fixture name.".into());
            }
            item.name = name.trim().to_owned();
        }
        if self.ceiling
            && (!item.overhead()
                || self.wall.is_some()
                || self.elevation.is_some()
                || self.center_height.is_some())
        {
            return Err("Use ceiling only for overhead fixtures, without a wall, elevation or center_height.".into());
        }
        let bottom = match (self.elevation, self.center_height) {
            (Some(_), Some(_)) => {
                return Err("Specify bottom elevation or center_height, not both.".into());
            }
            (Some(z), None) => z,
            (None, Some(z)) => z - item.height * 0.5,
            _ if self.id.is_some() => item.elevation,
            _ => match kind {
                _ if item.overhead() => 0., // Determined at the final position.
                "wall-light-point" => 1800. - item.height * 0.5,
                "switch" | "shutter-feed" => 1100. - item.height * 0.5,
                _ if plate(kind) => 300. - item.height * 0.5,
                _ => item.elevation,
            },
        };
        item.elevation = bottom;
        item.angle = self.angle.unwrap_or(item.angle);
        if !item.valid() {
            return Err(
                "Check size [width,depth,height] in mm, angle and non-negative bottom elevation."
                    .into(),
            );
        }
        Ok(item)
    }

    fn install(
        &self,
        plan: &mut Builder<'_>,
        frame: &Frame,
        default_room: Option<&RoomRef>,
    ) -> Result<Value> {
        let l = &plan.home.levels[plan.level];
        let room = self
            .room
            .as_ref()
            .or(default_room)
            .map(|r| r.resolve(l))
            .transpose()?;
        let panel = self
            .front_of
            .map(|id| {
                if self.wall.is_some() || self.angle.is_some() || self.ceiling {
                    return Err(
                        "Use front_of alone to orient a control on the cabinet or chase."
                            .to_string(),
                    );
                }
                l.item(id).filter(|p| supports_controls(p)).ok_or_else(|| {
                    format!("Select an electrical cabinet or chase for front_of, got {id}.")
                })
            })
            .transpose()?;
        let at = match self.at {
            Some(pt) => frame.map(pt)?,
            None => {
                self.id
                    .and_then(|id| l.item(id))
                    .or(panel)
                    .ok_or("Supply at for a new fixture or an existing fixture id.")?
                    .pos
            }
        };
        let mut item = self.candidate(l, at)?;
        let on_ceiling = self.ceiling
            || (item.overhead()
                && self.id.is_none()
                && self.elevation.is_none()
                && self.center_height.is_none());
        let gap = self.gap.unwrap_or(if panel.is_some() {
            0.
        } else if self.span_room {
            0.1
        } else if plate(&item.kind) {
            1.
        } else {
            18.
        });
        let adjust =
            self.adjust
                .unwrap_or(if self.span_room || frame.image == 0 || self.at.is_none() {
                    0.
                } else {
                    160.
                });
        if !(0.0..=1000.).contains(&gap) || !(0.0..=500.).contains(&adjust) {
            return Err("Use gap 0–1000 mm, adjust 0–500 mm.".into());
        }
        let mut mount = if let Some(p) = panel {
            if !panel_device(&item) || !within_height(p, &item) || item.width > p.width {
                return Err(format!(
                    "Fit a control within the {:.0} mm face of {}, between {:.0} and {:.0} mm above the floor.",
                    p.width,
                    p.id,
                    p.elevation,
                    p.elevation + p.height
                ));
            }
            let axis = rotate(Point::X, p.angle.to_radians());
            let pos = p.pos
                + axis * axis.dot(at - p.pos)
                + axis.perp() * ((p.depth + item.depth) * 0.5 + gap);
            Mount {
                pos,
                axis,
                wall: None,
            }
        } else if let Some(back) = self.wall {
            let plane = mounted(l, room, back, at, item.depth, gap)?;
            if self
                .angle
                .is_some_and(|angle| Point::from_angle(angle.to_radians()).dot(plane.axis) < 0.999)
            {
                return Err(
                    "Wall and angle disagree. Omit the angle to orient towards the room.".into(),
                );
            }
            plane
        } else {
            if self.gap.is_some() {
                return Err("A gap requires a wall.".into());
            }
            Mount {
                pos: at,
                axis: rotate(Point::X, item.angle.to_radians()),
                wall: None,
            }
        };
        if mount.wall.is_some() || panel.is_some() {
            item.angle = mount.axis.to_angle().to_degrees().rem_euclid(360.);
        }
        if self.span_room {
            if adjust > 0. {
                return Err("Omit adjust when fitting the full room span.".into());
            }
            let room = room.ok_or("Specify a room for span_room.")?;
            span_room(room, &mut mount, &mut item)?;
        }
        // Prefer the surveyed centre. Only if obstructed, search in small
        // increments along this same face. Never move a plate to another wall.
        let mut first = None;
        let mut tries = vec![Point::ZERO];
        let steps = (adjust / 5.).ceil() as usize;
        for i in 1..=steps {
            let d = (i as f64 * 5.).min(adjust);
            tries.extend([mount.axis * d, -mount.axis * d]);
            if self.wall.is_none() && panel.is_none() {
                tries.extend([mount.axis.perp() * d, -mount.axis.perp() * d]);
            }
        }
        let mut found = false;
        let mut recessed = false;
        for delta in tries {
            if plan.stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            item.pos = mount.pos + delta;
            if let Some(p) = panel
                && (item.pos - p.pos).dot(mount.axis).abs() + item.width * 0.5
                    > p.width * 0.5 + 0.01
            {
                first.get_or_insert(format!("Control extends past the edge of panel {}", p.id));
                continue;
            }
            if on_ceiling {
                let Some(z) = l.overhead_plane(&item) else {
                    first.get_or_insert("No ceiling at this point. Check the room or specify an explicit mounting height".into());
                    continue;
                };
                item.elevation = z - item.height;
                if !item.valid() {
                    first.get_or_insert("The fixture does not fit under this ceiling".into());
                    continue;
                }
            }
            let outside = room.is_some_and(|r| !r.contains(item.room_point()))
                || (room.is_none()
                    && !l.rooms.is_empty()
                    && !l.rooms.iter().any(|r| r.contains(item.room_point())));
            let reason = if outside {
                Some("Centre outside the specified floor or room".into())
            } else {
                geometry::collisions(l, &item).into_iter().next()
            };
            let Some(why) = reason else {
                found = true;
                break;
            };
            if !outside
                && item.faceplate()
                && let Some(w) = mount.wall.and_then(|id| l.wall(id))
            {
                // A flat plate behind a built-in appliance can sit flush in
                // the plaster. Keep the specified lateral coordinate and height.
                item.pos -= mount.axis.perp() * (item.depth + gap);
                if item.recessed_in(w) && geometry::collisions(l, &item).is_empty() {
                    found = true;
                    recessed = true;
                    break;
                }
            }
            first.get_or_insert(why);
        }
        if !found {
            let wall = mount
                .wall
                .map(|id| format!(" on wall {id}"))
                .unwrap_or_default();
            return Err(format!(
                "{} at [{:.0},{:.0}] mm{wall}. Check the side, size or position (up to {:.0} mm adjustment tried).",
                first.unwrap_or_default(),
                mount.pos.x,
                mount.pos.y,
                adjust
            ));
        }
        let room_id = l
            .rooms
            .iter()
            .find(|r| r.contains(item.room_point()))
            .map(|r| r.id);
        let command = if let Some(id) = self.id {
            Command::Position {
                id,
                at: item.pos,
                angle: (mount.wall.is_some() || panel.is_some() || self.angle.is_some())
                    .then_some(item.angle),
                elevation: Some(item.elevation),
            }
        } else {
            Command::Place {
                kind: item.kind.clone(),
                at: item.pos,
                angle: item.angle,
                elevation: Some(item.elevation),
            }
        };
        let id = plan.push(command)?.ok_or("Unable to position fixture.")?;
        let source = plan.home.levels[plan.level]
            .item(id)
            .ok_or("Choose a furniture or installation kind.")?;
        let rename = source.name != item.name;
        if size(source) != size(&item) {
            plan.push(Command::Resize {
                id,
                width: item.width,
                depth: item.depth,
                height: item.height,
            })?;
        }
        if rename {
            plan.push(Command::Rename {
                id,
                name: item.name.clone(),
            })?;
        }
        if self.finish.is_some() || self.color.is_some() {
            plan.push(Command::Finish {
                id,
                part: SurfacePart::Main,
                finish: self.finish,
                color: self.color.unwrap_or(item.surface.color),
            })?;
        }
        let mut installed = json!({"id":id,"kind":item.kind,"at_mm":[item.pos.x.round(),item.pos.y.round()],"room":room_id,"wall":mount.wall,
            "center_height":item.elevation+item.height*0.5,"recessed":recessed,"adjustment_mm":mount.pos.distance(item.pos).round()});
        if self.span_room {
            installed["length_mm"] = json!(item.width.round());
        }
        if let Some(panel) = self.front_of {
            installed["front_of"] = json!(panel);
        }
        Ok(installed)
    }
}

impl Fixtures {
    pub fn commands(
        &self,
        p: &Project,
        level: usize,
        stop: &AtomicBool,
    ) -> Result<(Vec<Command>, Value)> {
        if level >= p.levels.len() || !(1..=48).contains(&self.items.len()) {
            return Err("Supply 1–48 fixtures on a valid level.".into());
        }
        let mut plan = Builder {
            home: p.clone(),
            level,
            edits: vec![],
            stop,
        };
        let mut installed = vec![];
        let mut errors = vec![];
        for (index, spec) in self.items.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            match spec.install(&mut plan, &self.frame, self.room.as_ref()) {
                Ok(result) => installed.push(result),
                Err(message) => errors.push(format!("items[{index}] {}: {message}", spec.kind)),
            }
            if errors.len() >= 8 {
                break;
            }
        }
        if !errors.is_empty() {
            return Err(format!("Batch unchanged. {}", errors.join(" | ")));
        }
        Ok((
            plan.edits,
            json!({"installed":installed,"adjustment_mm":"Distance moved to clear obstructions after snapping. Review any nonzero adjustments."}),
        ))
    }
}

//! Compile measurements from a drawing into ordinary editable walls, rooms
//! and openings. Pixels describe positions only. Physical dimensions and
//! finish offsets are always millimetres, independent of the sheet scale.
use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
mod fit;
mod refit;
pub use refit::Refit;
mod fixtures;
mod outside;
mod review;
pub use review::Review;
mod connections;
pub use connections::Connections;
pub use fixtures::Fixtures;
pub use outside::Outdoor;

/// Use an independent registration for each sheet. Defaults to model space.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub image: usize,
    pub origin: Point,
    pub mm_per_pixel: f64,
    pub y_mm_per_pixel: Option<f64>,
    #[serde(default)]
    pub offset: Point,
    #[serde(default)]
    pub degrees: f64,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            image: 0,
            origin: Point::ZERO,
            mm_per_pixel: 1.,
            y_mm_per_pixel: None,
            offset: Point::ZERO,
            degrees: 0.,
        }
    }
}

impl Frame {
    /// Convert a measured model point back to the original sheet, including
    /// the rotation and separate horizontal and vertical calibration.
    pub fn pixel(&self, point: Point) -> Point {
        let scale = pt(
            self.mm_per_pixel,
            self.y_mm_per_pixel.unwrap_or(self.mm_per_pixel),
        );
        self.origin + rotate(point - self.offset, -self.degrees.to_radians()) / scale
    }

    pub fn map(&self, point: Point) -> Result<Point> {
        let scale = pt(
            self.mm_per_pixel,
            self.y_mm_per_pixel.unwrap_or(self.mm_per_pixel),
        );
        if !valid(self.origin)
            || !valid(self.offset)
            || !(0.001..=5000.).contains(&scale.min_element())
            || scale.max_element() > 5000.
            || !(-360.0..=360.0).contains(&self.degrees)
        {
            return Err(
                "Supply a finite image origin, positive mm per pixel, and a valid rotation.".into(),
            );
        }
        let p = self.offset + rotate((point - self.origin) * scale, self.degrees.to_radians());
        if !valid(p) {
            return Err("Position outside the plan. Check your sheet scale.".into());
        }
        Ok(p)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    points: Vec<Point>,
    thickness: Option<f64>,
    thickness_tolerance: Option<f64>,
    #[serde(default)]
    open: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Space {
    #[serde(default)]
    shaft: bool,
    name: String,
    at: Point,
    area_m2: Option<f64>,
    width: Option<f64>,
    depth: Option<f64>,
    finish: Option<Finish>,
    tile_mm: Option<Point>,
    color: Option<Paint>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Span {
    at: Point,
    axis: Axis,
    #[serde(default)]
    extent: bool,
    mm: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    pub kind: OpeningKind,
    pub at: Point,
    pub width: f64,
    pub height: Option<f64>,
    pub sill: Option<f64>,
    pub toward: Option<Point>,
    pub hinge: Option<Point>,
    #[serde(default)]
    pub settings: Joinery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Survey {
    #[serde(default)]
    frame: Frame,
    walls: Vec<Run>,
    rooms: Vec<Space>,
    #[serde(default)]
    openings: Vec<Cut>,
    #[serde(default)]
    spans: Vec<Span>,
    snap: Option<f64>,
    max_shift: Option<f64>,
    #[serde(default)]
    thickness_tolerance: f64,
    #[serde(default)]
    show_dimensions: bool,
    project: Option<String>,
    level_name: Option<String>,
    north: Option<f64>,
}

#[derive(Clone, Copy)]
struct Segment {
    run: usize,
    a: Point,
    b: Point,
    thickness: f64,
    open: bool,
}

impl Survey {
    fn segments(&self) -> Result<Vec<Segment>> {
        let mut segments = vec![];
        for (index, run) in self.walls.iter().enumerate() {
            if run.points.len() < 2 || run.points.len() > 97 {
                return Err("Provide at least two points per wall path.".into());
            }
            let thickness = if run.open {
                5.
            } else {
                run.thickness.unwrap_or(THICKNESS)
            };
            for pair in run.points.windows(2) {
                segments.push(Segment {
                    run: index,
                    a: self.frame.map(pair[0])?,
                    b: self.frame.map(pair[1])?,
                    thickness,
                    open: run.open,
                });
            }
            if segments.len() > 96 {
                return Err("Use up to 96 wall segments in a measured plan.".into());
            }
        }
        if segments.len() < 3 {
            return Err("Supply the wall paths around the rooms.".into());
        }
        Ok(segments)
    }

    fn named<'a>(&self, level: &'a Level) -> Result<Vec<(&'a Room, Point)>> {
        let mut named = vec![];
        for space in &self.rooms {
            let at = self.frame.map(space.at)?;
            let Some(r) = level.rooms.iter().find(|r| r.contains(at)) else {
                return Err(format!(
                    "{} is not enclosed at [{:.1},{:.1}]. Found {} closed rooms. Connect wall endpoints, include a full open separator across every open boundary, and place the label inside.",
                    space.name,
                    space.at.x,
                    space.at.y,
                    level.rooms.len()
                ));
            };
            if let Some(i) = named
                .iter()
                .position(|(other, _): &(&Room, Point)| other.id == r.id)
            {
                return Err(format!(
                    "{} and {} are inside the same face. Close the gap or use an open separator on the shared boundary.",
                    self.rooms[i].name, space.name
                ));
            }
            named.push((r, at));
        }
        if named.len() != level.rooms.len() {
            let centers = level
                .rooms
                .iter()
                .filter(|r| !named.iter().any(|(s, _)| s.id == r.id))
                .take(8)
                .map(|r| {
                    format!(
                        "[{:.0},{:.0}] ({:.2} m²)",
                        r.center().x,
                        r.center().y,
                        r.area()
                    )
                })
                .collect::<Vec<_>>();
            return Err(format!(
                "Unlabelled enclosed areas in model mm: {}. Add a label to rooms for each missing face. For an enclosed service shaft give its name, at and shaft:true to omit its floor and usable area.",
                centers.join(", ")
            ));
        }
        Ok(named)
    }

    /// Build in a scratch project during fitting. Only the final geometry
    /// allocates IDs in the prospective editor transaction.
    fn measures(&self, level: &Level, report_values: bool) -> Result<(Vec<f64>, Vec<Value>)> {
        let mut values = vec![];
        let mut report = vec![];
        for ((room, _), space) in self.named(level)?.into_iter().zip(&self.rooms) {
            let (lo, hi) = bounds(room.points.iter().copied()).ok_or("Missing room boundary.")?;
            let size = hi - lo;
            let area = room.area();
            if let Some(target) = space.area_m2 {
                if !(0.01..=100_000.).contains(&target) {
                    return Err("Use positive usable areas in m².".into());
                }
                // Prioritise printed areas over spans rounded to whole cm.
                values.push((area - target) * 3000.);
            }
            for (dim, target) in [(size.x, space.width), (size.y, space.depth)] {
                if let Some(mm) = target {
                    values.push(dimension_error(dim, mm)?);
                }
            }
            if report_values {
                report.push(
                json!({"name":space.name,"shaft":space.shaft,"area_m2":(area*10000.).round()/10000.,
                "target_m2":space.area_m2,"bounds_mm":[size.x.round(),size.y.round()]}),
            );
            }
        }
        for span in &self.spans {
            let at = self.frame.map(span.at)?;
            let room = level.rooms.iter().find(|r| r.contains(at)).ok_or_else(|| {
                format!(
                    "Put the {:.0} mm span point strictly inside its room.",
                    span.mm
                )
            })?;
            let clear = span.length(room, at)?;
            values.push(dimension_error(clear, span.mm)?);
            if report_values {
                report.push(
                    json!({"through":span.at,"target_mm":span.mm,"measured_mm":clear.round()}),
                );
            }
        }
        Ok((values, report))
    }

    pub fn commands(
        &self,
        p: &Project,
        level: usize,
        stop: &AtomicBool,
    ) -> Result<(Vec<Command>, Value)> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        if !l.rooms.is_empty() || !l.walls.is_empty() || !l.items.is_empty() {
            return Err(
                "Use an empty level or replace the unapproved preview on an empty level.".into(),
            );
        }
        if !(1..=64).contains(&self.rooms.len())
            || self.openings.len() > 128
            || self.spans.len() > 64
            || self
                .rooms
                .iter()
                .any(|r| r.name.trim().is_empty() || r.name.len() > 128)
        {
            return Err("Use 1–64 named rooms, up to 64 spans and up to 128 openings.".into());
        }
        let (segments, shift) = fit::solve(self, stop)?;
        let mut thicknesses = std::collections::BTreeMap::new();
        for segment in segments.iter().filter(|s| !s.open) {
            let initial = self.walls[segment.run].thickness.unwrap_or(THICKNESS);
            if (initial - segment.thickness).abs() >= 0.5 {
                thicknesses.insert(segment.run, segment.thickness.round());
            }
        }
        let mut plan = super::floor::Builder {
            home: p.clone(),
            level,
            edits: vec![],
            stop,
        };
        for s in &segments {
            let length = s.a.distance(s.b);
            let openings = if s.open {
                vec![WallCut {
                    kind: OpeningKind::Passage,
                    offset: length * 0.5,
                    width: length,
                    height: Some(HEIGHT),
                    sill: None,
                    swing: None,
                }]
            } else {
                Vec::new()
            };
            plan.push(Command::AddWall {
                a: s.a,
                b: s.b,
                thickness: Some(s.thickness),
                openings,
            })?;
        }
        let (residuals, metrics) = self.measures(&plan.home.levels[level], true)?;
        let ids = self
            .named(&plan.home.levels[level])?
            .iter()
            .map(|(r, _)| r.id)
            .collect::<Vec<_>>();
        for (id, space) in ids.into_iter().zip(&self.rooms) {
            plan.push(Command::Rename {
                id,
                name: space.name.trim().to_owned(),
            })?;
            if space.shaft {
                plan.push(Command::SetFloorVisible { id, visible: false })?;
                continue;
            }
            if space.finish.is_some() || space.color.is_some() || space.tile_mm.is_some() {
                let color = space.color.unwrap_or(
                    match space.finish.or(space.tile_mm.map(|_| Finish::Tile)) {
                        Some(
                            Finish::Tile | Finish::Stone | Finish::Concrete | Finish::Terrazzo,
                        ) => [207, 208, 203],
                        _ => OAK,
                    },
                );
                plan.push(Command::Finish {
                    id,
                    part: SurfacePart::Main,
                    finish: space.finish.or(space.tile_mm.map(|_| Finish::Tile)),
                    color,
                })?;
                if let Some(size) = space.tile_mm {
                    plan.push(Command::TileSize { id, size })?;
                }
            }
        }
        if self.project.is_some() || self.level_name.is_some() || self.north.is_some() {
            plan.push(Command::PlanInfo {
                project: self.project.clone(),
                level_name: self.level_name.clone(),
                north: self.north,
            })?;
        }
        for (i, cut) in self.openings.iter().enumerate() {
            cut.add(&mut plan, &self.frame).map_err(|why| {
                format!(
                    "openings[{i}] {:?} at [{:.1},{:.1}]: {why}",
                    cut.kind, cut.at.x, cut.at.y
                )
            })?;
        }
        if self.show_dimensions {
            for span in &self.spans {
                let at = self.frame.map(span.at)?;
                let room = plan.home.levels[level]
                    .rooms
                    .iter()
                    .find(|r| r.contains(at))
                    .ok_or("Missing room for printed span.")?;
                let [a, b] = span.ends(room, at)?;
                plan.push(Command::Note {
                    at: a,
                    end: Some(b),
                    text: String::new(),
                    style: LabelStyle::default(),
                })?;
            }
        }
        let mismatch = residuals.iter().any(|diff| diff.abs() >= 5.);
        let report = json!({"measurements":metrics,"max_axis_adjustment_mm":shift.round(),
            "check_dimensions":mismatch,"adjusted_thickness_mm_by_wall_index":thicknesses,
            "guidance":if mismatch {"Compare the measured values above with the printed dimensions. Use extent:true for dimensions referring to extrema. If thicknesses are estimated, try thickness_tolerance. Use correct_drawing to fix the shell before fitting it out."}else{"Measurements fitted. Inspect openings and continue with any outdoor areas and fixtures."}});
        Ok((plan.edits, report))
    }
}

fn dimension_error(actual: f64, mm: f64) -> Result<f64> {
    if !(10.0..=1_000_000.).contains(&mm) {
        return Err("Enter positive dimensions in millimetres.".into());
    }
    Ok(actual - mm)
}

impl Span {
    fn length(&self, room: &Room, at: Point) -> Result<f64> {
        let [a, b] = self.ends(room, at)?;
        Ok(a.distance(b))
    }
    fn ends(&self, room: &Room, at: Point) -> Result<[Point; 2]> {
        let axis = match self.axis {
            Axis::X => Point::X,
            Axis::Y => Point::Y,
        };
        if self.extent {
            let (lo, hi) = bounds(room.points.iter().copied()).ok_or("Missing room boundary.")?;
            return Ok([lo, hi].map(|p| at + axis * axis.dot(p - at)));
        }
        let mut lo = f64::NEG_INFINITY;
        let mut hi = f64::INFINITY;
        for (a, b) in edges(&room.points) {
            let h = axis.perp_dot(a - at);
            let k = axis.perp_dot(b - at);
            if (h > 0.) != (k > 0.) {
                let t = axis.dot(a.lerp(b, h / (h - k)) - at);
                if t < 0. {
                    lo = lo.max(t);
                } else {
                    hi = hi.min(t);
                }
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Err("No clear span here. Choose a point inside the room.".into());
        }
        Ok([at + lo * axis, at + hi * axis])
    }
}

impl Cut {
    fn add(&self, plan: &mut super::floor::Builder<'_>, frame: &Frame) -> Result<()> {
        let at = frame.map(self.at)?;
        let hinge = self.hinge.map(|v| frame.map(v)).transpose()?;
        let toward = self.toward.map(|v| frame.map(v)).transpose()?;
        let width = self.width;
        let kind = self.kind;
        if !(10.0..=100_000.).contains(&width) {
            return Err("Use an opening width in millimetres.".into());
        }
        let mut proto = Opening::new(0, kind, 0.);
        proto.width = width;
        proto.sill = self.sill.unwrap_or(proto.sill);
        proto.height = self.height.unwrap_or(proto.height.min(HEIGHT - proto.sill));
        let level = &plan.home.levels[plan.level];
        let mut nearest = None;
        // Project a measured symbol onto the nearest free interval. This also
        // places a fixed light flush against an adjoining glazed door.
        for wall in &level.walls {
            let n = wall.length();
            if n + 0.001 < width {
                continue;
            }
            let (offset, distance) = wall.project(at);
            if distance > 325. {
                continue;
            }
            let mut used: Vec<_> = wall
                .openings
                .iter()
                .filter(|o| o.sill < proto.sill + proto.height && o.sill + o.height > proto.sill)
                .map(Opening::range)
                .collect();
            // Reserve the thickness of a crossing partition at a T-joint.
            // A wall that continues on the other side is not a free jamb.
            let axis = (wall.b - wall.a).normalize();
            for other in level
                .walls
                .iter()
                .filter(|w| w.id != wall.id && !w.divider())
            {
                let dir = (other.b - other.a).normalize();
                let cross = axis.perp_dot(dir);
                if cross.abs() < 0.1 {
                    continue;
                }
                let s = (other.a - wall.a).perp_dot(dir) / cross;
                let t = (other.a - wall.a).perp_dot(axis) / cross;
                if !(-JOIN..=n + JOIN).contains(&s) || !(-JOIN..=other.length() + JOIN).contains(&t)
                {
                    continue;
                }
                let half = other.thickness * 0.5 / cross.abs();
                used.push(((s - half).max(0.), (s + half).min(n)));
            }
            used.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut left: f64 = 0.;
            for (right, end) in used.into_iter().chain([(n, n)]) {
                if right - left + 0.001 >= width {
                    let center = offset.clamp(
                        left + width / 2.,
                        (right - width / 2.).max(left + width / 2.),
                    );
                    let distance = wall.point(center).distance(at);
                    if distance <= 325. && nearest.as_ref().is_none_or(|(_, _, d)| distance < *d) {
                        nearest = Some((wall, center, distance));
                    }
                }
                left = left.max(end);
            }
        }
        let (w,offset,_)=nearest.ok_or_else(||format!("No clear {:.0} mm wall interval near {:?} at [{:.1},{:.1}]. Check wall endpoints, neighbouring openings and width.",width,kind,self.at.x,self.at.y))?;
        let center = w.point(offset);
        let unit = (w.b - w.a).normalize();
        let flip = toward.is_some_and(|p| unit.perp_dot(p - center) < 0.);
        let mut settings = self.settings.clone();
        // Windows already include their glazing. Accept a redundant
        // glazed:true on a window just as we accept an explicit sill.
        if kind == OpeningKind::Window {
            settings.glazed = false;
            if settings.sash == WindowSash::Fixed {
                settings.right = false;
            }
            if settings.open == 0 {
                settings.open = 100;
            }
        }
        if settings.original {
            return Err("A new opening has no imported frame.".into());
        }
        if let Some(hinge) = hinge {
            if kind != OpeningKind::Door && settings.sash == WindowSash::Fixed {
                return Err("Only hinged doors or opening windows have a hinge.".into());
            }
            settings.right = unit.dot(hinge - center) > 0.;
        }
        if !settings.valid(kind) {
            return Err("Check sash, style and shutter. Windows take sash, fixed_lower and shutter. Double style, glazed and open percentage apply to doors.".into());
        }
        let id = plan
            .push(Command::Open {
                wall: w.id,
                kind,
                offset,
                width,
                height: Some(proto.height),
                sill: self.sill,
            })?
            .ok_or("Opening failed.")?;
        if flip || settings != Joinery::default() {
            plan.push(Command::Fit { id, settings, flip })?;
        }
        Ok(())
    }
}

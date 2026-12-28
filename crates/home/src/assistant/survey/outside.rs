//! A terrace uses a real floor and separate, editable sections of guardrail.
//! Its usable polygon never contributes to the indoor area.
use super::super::floor::Builder;
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    edge: usize,
    mm: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outdoor {
    #[serde(default)]
    frame: Frame,
    name: String,
    points: Vec<Point>,
    area_m2: Option<f64>,
    #[serde(default)]
    lengths: Vec<Side>,
    #[serde(default)]
    rails: Vec<usize>,
    #[serde(default)]
    screens: Vec<usize>,
    rail_height: Option<f64>,
    screen_height: Option<f64>,
    finish: Option<Finish>,
    tile_mm: Option<Point>,
    color: Option<Paint>,
    max_shift: Option<f64>,
    snap: Option<f64>,
    align_edge: Option<usize>,
    #[serde(default)]
    show_dimensions: bool,
}

impl Outdoor {
    fn measures(&self, points: &[Point]) -> Result<Vec<f64>> {
        if !simple_polygon(points) {
            return Err("Use a non-crossing outdoor perimeter. Omit a repeated end point.".into());
        }
        let mut errors = vec![];
        if let Some(area) = self.area_m2 {
            if !(0.01..=100_000.).contains(&area) {
                return Err("Use a positive outdoor area in m².".into());
            }
            errors.push((signed_area(points).abs() / 1e6 - area) * 3000.);
        }
        for side in &self.lengths {
            let a = points.get(side.edge).ok_or("Edge numbers start at zero.")?;
            errors.push(dimension_error(
                a.distance(points[(side.edge + 1) % points.len()]),
                side.mm,
            )?);
        }
        Ok(errors)
    }

    pub fn commands(
        &self,
        p: &Project,
        level: usize,
        stop: &AtomicBool,
    ) -> Result<(Vec<Command>, Value)> {
        let l = p.levels.get(level).ok_or("Unknown level")?;
        let mut points = self
            .points
            .iter()
            .map(|&v| self.frame.map(v))
            .collect::<Result<Vec<_>>>()?;
        if points.len() > 1 && points[0] == *points.last().unwrap() {
            points.pop();
        }
        let count = points.len();
        if !(3..=64).contains(&count)
            || self.rails.len() + self.screens.len() > count
            || self.lengths.len() > count
            || self.name.trim().is_empty()
            || self.name.len() > 128
        {
            return Err("Supply a terrace name, 3–64 corners and at most one protection and one dimension per side.".into());
        }
        let snap = self
            .snap
            .unwrap_or(if self.frame.image == 0 { 1. } else { 18. });
        let (mut points, shift) =
            fit::polygon(&points, snap, self.max_shift.unwrap_or(200.), stop, |pts| {
                self.measures(pts)
            })?;
        let mut align = Point::ZERO;
        let mut turn = 0.;
        // The printed edge may be slightly skewed relative to the wall. A
        // translation alone would leave a wedge-shaped gap at the threshold.
        // Rotate about the midpoint, keeping the fitted lengths and area.
        if let Some(edge) = self.align_edge {
            let (a, b) = edges(&points)
                .nth(edge)
                .ok_or("Check the edge to align to the facade.")?;
            let along = (b - a).normalize();
            let sign = signed_area(&points).signum();
            let center = (a + b) * 0.5;
            let (shift, angle) = l.walls.iter()
                .filter(|w| !w.divider() && !w.fitted_front && w.arc.abs() < 0.001)
                .filter_map(|w| {
                    let mut axis = (w.b - w.a).normalize();
                    if along.dot(axis) < 0. {
                        axis = -axis;
                    }
                    let angle = along.perp_dot(axis).atan2(along.dot(axis));
                    let u = along.dot(w.a - a);
                    let v = along.dot(w.b - a);
                    let overlap = u.max(v).min(a.distance(b)) - u.min(v).max(0.);
                    let normal = axis.perp() * sign;
                    let shift = normal.dot(w.a - center) + w.thickness * 0.5;
                    let max_distance = shift.abs() + along.perp_dot(axis).abs() * a.distance(b) * 0.5;
                    (overlap >= 100. && angle.abs() <= 2f64.to_radians() && max_distance <= 400.)
                        .then_some((normal * shift, angle))
                })
                .min_by(|a,b| a.0.length_squared().total_cmp(&b.0.length_squared()))
                .ok_or("No straight facade within 400 mm and 2 degrees of this edge. Check the registration or omit align_edge.")?;
            align = shift;
            turn = angle;
            for v in &mut points {
                *v = center + rotate(*v - center, turn) + align;
            }
        }
        for r in &l.rooms {
            if !geometry::disjoint(&r.points, &points) {
                return Err(format!(
                    "The outside floor intersects {}. Use the exterior face, check the calibration or set align_edge.",
                    r.name
                ));
            }
        }
        let mut plan = Builder {
            home: p.clone(),
            level,
            edits: vec![],
            stop,
        };
        let id = plan
            .push(Command::AddFloor {
                points: points.clone(),
                name: self.name.trim().to_owned(),
            })?
            .ok_or("Missing outdoor floor.")?;
        plan.push(Command::SetOutdoor { id, outdoor: true })?;
        plan.push(Command::Finish {
            id,
            part: SurfacePart::Main,
            finish: Some(self.finish.unwrap_or(Finish::Tile)),
            color: self.color.unwrap_or([197, 193, 182]),
        })?;
        if let Some(size) = self.tile_mm {
            plan.push(Command::TileSize { id, size })?;
        }
        if self.show_dimensions {
            let sign = signed_area(&points).signum();
            for side in &self.lengths {
                let a = points[side.edge];
                let b = points[(side.edge + 1) % count];
                let shift = (b - a).normalize().perp() * sign * 310.;
                plan.push(Command::Note {
                    at: a + shift,
                    end: Some(b + shift),
                    text: String::new(),
                    style: LabelStyle::default(),
                })?;
            }
        }
        let mut guards = vec![None; count];
        for (sides, kind, height) in [
            (&self.rails, "guardrail", self.rail_height.unwrap_or(1050.)),
            (
                &self.screens,
                "privacy-screen",
                self.screen_height.unwrap_or(2000.),
            ),
        ] {
            if !(100.0..=10_000.).contains(&height) {
                return Err("Check rail and screen heights in mm.".into());
            }
            for &i in sides {
                if i >= count || guards[i].replace((kind, height)).is_some() {
                    return Err("Choose distinct exposed edges starting at 0. Do not fit a rail and privacy screen to the same edge.".into());
                }
            }
        }
        let depth = 60.;
        let mut sections = vec![];
        for (i, (a, b)) in edges(&points).enumerate() {
            let Some((kind, height)) = guards[i] else {
                continue;
            };
            let axis = (b - a).normalize();
            let prev = (i + count - 1) % count;
            let next = (i + 1) % count;
            let trim = |idx: usize, at: Point, toward: Point, adjacent: Point| {
                if guards[idx].is_none() {
                    return depth * 0.6;
                }
                let cosine = toward.dot((adjacent - at).normalize()).clamp(-1., 0.999);
                depth * 0.5 * ((1. + cosine) / (1. - cosine)).sqrt() + 0.1
            };
            let mut start = trim(prev, a, axis, points[prev]);
            let mut end = trim(next, b, -axis, points[(i + 2) % count]);
            // Shorten the end against a projecting facade reveal. Never
            // discard an edge or jump across a mid-span obstruction.
            let fits = |lo: f64, hi: f64| {
                let mut piece = catalog::make(kind, 0, a + axis * ((lo + hi) * 0.5)).unwrap();
                piece.width = hi - lo;
                piece.angle = axis.to_angle().to_degrees();
                piece.height = height;
                geometry::collisions(&plan.home.levels[level], &piece).is_empty()
            };
            let length = a.distance(b);
            let half = length * 0.5;
            if start + end + 20. < length && !fits(start, length - end) {
                for (tail, cut) in [(false, &mut start), (true, &mut end)] {
                    let ok = |delta: f64| {
                        if tail {
                            fits(half, length - delta)
                        } else {
                            fits(delta, half)
                        }
                    };
                    if *cut >= half || ok(*cut) {
                        continue;
                    }
                    let (mut lo, mut hi) = (*cut, (*cut + 300.).min(half - 10.));
                    if !ok(hi) {
                        continue;
                    }
                    for _ in 0..12 {
                        let m = (lo + hi) * 0.5;
                        if ok(m) {
                            hi = m;
                        } else {
                            lo = m;
                        }
                    }
                    *cut = hi + 0.1;
                }
            }
            let width = a.distance(b) - start - end;
            if width < 20. {
                return Err(format!(
                    "Edge {i} is too short for a guard. Leave tiny returns clear."
                ));
            }
            let at = a + axis * (start + width * 0.5);
            let id = plan
                .push(Command::Place {
                    kind: kind.into(),
                    at,
                    angle: axis.to_angle().to_degrees(),
                    elevation: Some(0.),
                })?
                .unwrap();
            plan.push(Command::Resize {
                id,
                width,
                depth,
                height,
            })?;
            sections.push(json!({"edge":i,"id":id,"kind":kind,"width_mm":width.round(),"height_mm":height,"end_insets_mm":[start.round(),end.round()]}));
        }
        let l = &plan.home.levels[level];
        let report = json!({"name":self.name,"area_m2":(l.room(id).unwrap().area()*10000.).round()/10000.,
            "target_m2":self.area_m2,"check_dimensions":self.measures(&points)?.iter().any(|d|d.abs()>5.),
            "edges_mm":edges(&points).map(|(a,b)|a.distance(b).round()).collect::<Vec<_>>(),
            "max_adjustment_mm":shift.round(),"alignment_mm":align,"alignment_degrees":turn.to_degrees(),"guards":sections,
            "indoor_m2":(l.area()*100.).round()/100.,"outdoor_m2":(l.outdoor_area()*100.).round()/100.});
        Ok((plan.edits, report))
    }
}
